mod chat;
mod editor;
mod page;
mod sidebar;
mod style;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use chrono::{Local, NaiveDate};
use gpui_kit::base::{Disableable, Selectable};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::text::TextView;
use gpui_kit::component::theme::Theme;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme, Icon, TitleBar, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::agent::{self, Event};
use crate::config::Config;
use crate::jobs;
use crate::store::{Item, Job, Kind, NewItem, Patch, STAMP, Store, View};
use chat::Chat;
use editor::{Editor, EditorEvent};
use sidebar::VIEWS;
use style::{icon_button, keys};

const FILING: &str = "Filing your inbox";

actions!(notepad, [FocusCapture, ToggleSidebar, ToggleChat, ToggleBrief, QuickFind]);

pub fn run(cfg: Config, store: Store) {
    gpui_kit::application().with_assets(gpui_kit::assets::AllAssets).run(move |cx| {
        gpui_kit::init(cx);
        cx.bind_keys([
            KeyBinding::new(shortcut("n"), FocusCapture, None),
            KeyBinding::new(shortcut("\\"), ToggleSidebar, None),
            KeyBinding::new(shortcut("j"), ToggleChat, None),
            KeyBinding::new(shortcut("b"), ToggleBrief, None),
            KeyBinding::new(shortcut("k"), QuickFind, None),
        ]);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1200.), px(760.)), cx)),
            window_min_size: Some(size(px(720.), px(480.))),
            titlebar: Some(TitlebarOptions { title: Some("Notepad".into()), ..TitleBar::title_bar_options() }),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            style::apply_theme(window, cx);
            cx.new(|cx| Workspace::new(Rc::new(store), cfg, window, cx))
        })
        .detach_and_log_err(cx);
    });
}

fn shortcut(key: &str) -> &'static str {
    format!("{}-{key}", if cfg!(target_os = "macos") { "cmd" } else { "ctrl" }).leak()
}

#[derive(Clone, PartialEq)]
enum Page {
    Items(View),
    Jobs,
}

pub struct Workspace {
    store: Rc<Store>,
    cfg: Config,
    page: Page,
    items: Vec<Item>,
    areas: Vec<String>,
    counts: HashMap<View, usize>,
    jobs: Vec<Job>,
    brief: Option<Item>,
    selected: Option<i64>,
    editor: Option<(Entity<Editor>, Subscription)>,
    capture: Entity<InputState>,
    saved: Option<Task<()>>,
    chat: Entity<Chat>,
    error: Option<SharedString>,
    busy: Vec<String>,
    filing: bool,
    file_again: bool,
    file_timer: Option<Task<()>>,
    running_jobs: HashSet<i64>,
    version: i64,
    show_sidebar: bool,
    show_chat: bool,
    show_brief: bool,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    fn new(store: Rc<Store>, cfg: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let capture = cx.new(|cx| InputState::new(window, cx).placeholder("Take a note, a task, an idea…"));
        capture.update(cx, |input, cx| input.focus(window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&capture, window, |this, _, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.capture(window, cx);
                }
            }),
            cx.observe_window_appearance(window, |_, window, cx| Theme::change(window.appearance(), Some(window), cx)),
        ];
        let poll = cx.spawn(async |this, cx| {
            for tick in 0u64.. {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let alive = this.update(cx, |this, cx| {
                    this.poll(cx);
                    if tick % 30 == 0 {
                        this.run_due_jobs(cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        if store.take_fresh().unwrap_or(false) {
            let _ = store.add_job("Morning brief", "30 6 * * *", agent::BRIEF_PROMPT);
        }
        let chat = cx.new(|cx| Chat::new(cfg.clone(), window, cx));
        let mut workspace = Self {
            store,
            cfg,
            page: Page::Items(View::Today),
            items: Vec::new(),
            areas: Vec::new(),
            counts: HashMap::new(),
            jobs: Vec::new(),
            brief: None,
            selected: None,
            editor: None,
            capture,
            saved: None,
            chat,
            error: None,
            busy: Vec::new(),
            filing: false,
            file_again: false,
            file_timer: None,
            running_jobs: HashSet::new(),
            version: 0,
            show_sidebar: true,
            show_chat: false,
            show_brief: false,
            _poll: poll,
            _subscriptions: subscriptions,
        };
        workspace.reload(cx);
        if workspace.store.list(&View::Inbox, today()).is_ok_and(|inbox| !inbox.is_empty()) {
            workspace.arm_filing(cx);
        }
        workspace
    }

    fn report<T>(&mut self, result: anyhow::Result<T>) -> Option<T> {
        result.map_err(|e| self.error = Some(format!("{e:#}").into())).ok()
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        if let Page::Items(view) = &self.page {
            let items = self.store.list(view, today());
            self.items = self.report(items).unwrap_or_default();
        }
        let areas = self.store.areas();
        self.areas = self.report(areas).unwrap_or_default();
        let views = VIEWS.iter().map(|(_, _, view)| view.clone());
        let areas = self.areas.iter().map(|area| View::Area(area.clone()));
        self.counts =
            views.chain(areas).filter_map(|v| Some((v.clone(), self.store.count(&v, today()).ok()?))).collect();
        let jobs = self.store.jobs();
        self.jobs = self.report(jobs).unwrap_or_default();
        let briefs = self.store.list(&View::Brief, today());
        self.brief = self.report(briefs).and_then(|b| b.into_iter().next());
        self.version = self.store.data_version().unwrap_or_default();
        cx.notify();
    }

    fn poll(&mut self, cx: &mut Context<Self>) {
        if self.store.data_version().ok() != Some(self.version) {
            self.reload(cx);
        }
    }

    fn capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.capture.read(cx).value().trim().to_string();
        if text.is_empty() {
            return;
        }
        let new = NewItem { kind: Kind::Inbox, title: text, body: None, area: None, due: None, ext: None };
        let added = self.store.add(&new);
        if self.report(added).is_none() {
            return cx.notify();
        }
        self.capture.update(cx, |input, cx| input.set_value("", window, cx));
        self.saved = Some(cx.spawn(async |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            this.update(cx, |this, cx| {
                this.saved = None;
                cx.notify();
            })
            .ok();
        }));
        self.reload(cx);
        self.arm_filing(cx);
    }

    fn background(&mut self, label: &str, prompt: &str, cx: &mut Context<Self>) -> Task<Result<(), String>> {
        self.busy.push(label.to_string());
        self.error = None;
        cx.notify();
        let events = agent::start(&self.cfg, &(agent::header(&self.cfg) + prompt), None);
        cx.spawn(async move |_, _| {
            let mut result = Err("the run ended without a result".to_string());
            while let Ok(event) = events.recv().await {
                if let Event::Done(done) = event {
                    result = done;
                }
            }
            result
        })
    }

    fn finish(&mut self, label: &str, result: &Result<(), String>, cx: &mut Context<Self>) {
        if let Some(ix) = self.busy.iter().position(|b| b == label) {
            self.busy.remove(ix);
        }
        if let Err(e) = result {
            self.error = Some(format!("{label}: {e}").into());
        }
        self.reload(cx);
    }

    fn arm_filing(&mut self, cx: &mut Context<Self>) {
        self.file_timer = Some(cx.spawn(async |this, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            this.update(cx, |this, cx| this.file_inbox(cx)).ok();
        }));
    }

    fn file_inbox(&mut self, cx: &mut Context<Self>) {
        if self.filing {
            self.file_again = true;
            return;
        }
        self.filing = true;
        let run = self.background(FILING, agent::FILE_PROMPT, cx);
        cx.spawn(async move |this, cx| {
            let result = run.await;
            this.update(cx, |this, cx| {
                this.filing = false;
                this.finish(FILING, &result, cx);
                if std::mem::take(&mut this.file_again) {
                    this.file_inbox(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn run_due_jobs(&mut self, cx: &mut Context<Self>) {
        let now = Local::now().naive_local();
        let due: Vec<Job> = self.jobs.iter().filter(|j| jobs::is_due(j, now)).cloned().collect();
        for job in due {
            self.run_job(job, cx);
        }
    }

    fn run_job(&mut self, job: Job, cx: &mut Context<Self>) {
        if !self.running_jobs.insert(job.id) {
            return;
        }
        let label = format!("Running ‘{}’", job.name);
        let run = self.background(&label, &job.prompt, cx);
        cx.spawn(async move |this, cx| {
            let result = run.await;
            this.update(cx, |this, cx| {
                let at = Local::now().format(STAMP).to_string();
                let recorded = this.store.record_run(job.id, &at, result.as_ref().err().map_or("ok", String::as_str));
                this.report(recorded);
                this.running_jobs.remove(&job.id);
                this.finish(&label, &result, cx);
            })
            .ok();
        })
        .detach();
    }

    fn toggle_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_chat = !self.show_chat;
        if self.show_chat {
            self.chat.update(cx, |chat, cx| chat.focus(window, cx));
        }
        cx.notify();
    }

    fn toggle_brief(&mut self, cx: &mut Context<Self>) {
        self.show_brief = !self.show_brief;
        cx.notify();
    }

    fn title_bar(&self, cx: &mut Context<Self>) -> TitleBar {
        let theme = cx.theme();
        let search = h_flex()
            .id("quick-find")
            .w(px(360.))
            .h(px(26.))
            .px_3()
            .gap_2()
            .rounded(px(8.))
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .text_sm()
            .text_color(theme.muted_foreground)
            .cursor_pointer()
            .child(Icon::new(IconName::Search).size_4())
            .child(div().flex_1().child("Search or jump to…"))
            .child(div().text_xs().child(keys("K")))
            .on_click(|_, window, cx| window.dispatch_action(Box::new(QuickFind), cx));
        let toggle = |id: &'static str, icon, tip, on| icon_button(id, icon, tip).selected(on);
        TitleBar::new().child(
            h_flex()
                .w_full()
                .pr_2()
                .justify_between()
                .child(
                    toggle("toggle-sidebar", IconName::PanelLeft, "Sidebar", self.show_sidebar)
                        .on_click(cx.listener(|this, _, window, cx| this.toggle_sidebar(window, cx))),
                )
                .child(search)
                .child(
                    h_flex()
                        .gap_1()
                        .child(
                            toggle("toggle-brief", IconName::Newspaper, "Brief", self.show_brief)
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_brief(cx))),
                        )
                        .child(
                            toggle("toggle-chat", IconName::Sparkles, "Agent", self.show_chat)
                                .on_click(cx.listener(|this, _, window, cx| this.toggle_chat(window, cx))),
                        ),
                ),
        )
    }

    fn toggle_sidebar(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.show_sidebar = !self.show_sidebar;
        cx.notify();
    }

    fn remove_job(&mut self, id: i64, cx: &mut Context<Self>) {
        let removed = self.store.remove_job(id);
        self.report(removed);
        self.reload(cx);
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.close(cx);
        self.reload(cx);
    }

    fn open(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let item = self.store.get(id);
        let Some(item) = self.report(item) else {
            return cx.notify();
        };
        let editor = cx.new(|cx| Editor::new(self.store.clone(), item, window, cx));
        let subscription = cx.subscribe_in(&editor, window, |this, _, event, window, cx| match event {
            EditorEvent::Changed => this.reload(cx),
            EditorEvent::Closed => this.close(cx),
            EditorEvent::Deleted(item) => {
                this.close(cx);
                this.reload(cx);
                this.offer_undo(item.clone(), window, cx);
            }
        });
        self.selected = Some(id);
        self.editor = Some((editor, subscription));
        cx.notify();
    }

    fn offer_undo(&mut self, item: Item, window: &mut Window, cx: &mut Context<Self>) {
        let (store, workspace) = (self.store.clone(), cx.entity().downgrade());
        let note = Notification::new().message(format!("Deleted ‘{}’", item.title)).action(move |_, _, cx| {
            let (store, item, workspace) = (store.clone(), item.clone(), workspace.clone());
            Button::new("undo").label("Undo").on_click(cx.listener(move |note, _, window, cx| {
                let restored = store.restore(&item);
                workspace
                    .update(cx, |this, cx| {
                        this.report(restored);
                        this.reload(cx);
                    })
                    .ok();
                note.dismiss(window, cx);
            }))
        });
        window.push_notification(note.autohide(true), cx);
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        self.editor = None;
        cx.notify();
    }

    fn set_done(&mut self, id: i64, done: bool, cx: &mut Context<Self>) {
        let updated = self.store.update(id, &Patch { done: Some(done), ..Default::default() });
        if let Some(updated) = self.report(updated)
            && let Some(item) = self.items.iter_mut().find(|i| i.id == id)
        {
            *item = updated;
        }
        cx.notify();
    }

    fn brief_column(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let content = match &self.brief {
            Some(brief) => TextView::markdown("brief", brief.body.clone()).into_any_element(),
            None => div()
                .text_color(theme.muted_foreground)
                .child("No brief yet. It arrives at 06:30, or ask the agent for one.")
                .into_any_element(),
        };
        v_flex()
            .w(px(380.))
            .h_full()
            .border_l_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .child(
                div()
                    .px_4()
                    .py_2()
                    .text_color(theme.muted_foreground)
                    .child(self.brief.as_ref().map_or("Brief".to_string(), |b| b.title.clone())),
            )
            .child(v_flex().flex_1().min_h_0().px_4().pb_4().overflow_y_scrollbar().child(content))
    }

    fn jobs_page(&self, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let rows = self.jobs.iter().enumerate().map(|(ix, job)| {
            let (id, running) = (job.id, self.running_jobs.contains(&job.id));
            let last = match (&job.last_run, &job.last_status) {
                (Some(at), Some(status)) => format!("last run {} · {status}", at.replace('T', " ")),
                _ => "not run yet".into(),
            };
            let job_to_run = job.clone();
            h_flex()
                .px_3()
                .py_2()
                .gap_3()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(job.name.clone())
                        .child(div().text_xs().text_color(muted).child(format!("{} · {last}", job.schedule)))
                        .child(div().text_xs().text_color(muted).truncate().child(job.prompt.clone())),
                )
                .child(
                    Button::new(("run", ix))
                        .ghost()
                        .label(if running { "Running…" } else { "Run" })
                        .disabled(running)
                        .on_click(cx.listener(move |this, _, _, cx| this.run_job(job_to_run.clone(), cx))),
                )
                .child(
                    Button::new(("remove", ix))
                        .ghost()
                        .label("Remove")
                        .on_click(cx.listener(move |this, _, _, cx| this.remove_job(id, cx))),
                )
        });
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .px_4()
            .py_3()
            .gap_1()
            .when(self.jobs.is_empty(), |d| {
                d.child(div().m_auto().text_color(muted).child("No scheduled jobs. Ask the agent to schedule one."))
            })
            .children(rows)
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title_bar = self.title_bar(cx);
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(cx.listener(|this, _: &FocusCapture, window, cx| {
                this.capture.update(cx, |input, cx| input.focus(window, cx))
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, window, cx| this.toggle_sidebar(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleChat, window, cx| this.toggle_chat(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleBrief, _, cx| this.toggle_brief(cx)))
            .child(title_bar)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .when(self.show_sidebar, |d| d.child(self.sidebar(cx)))
                    .child(self.page(cx))
                    .children(self.editor.as_ref().map(|(editor, _)| editor.clone()))
                    .when(self.show_brief, |d| d.child(self.brief_column(cx)))
                    .when(self.show_chat, |d| d.child(self.chat.clone())),
            )
    }
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}
