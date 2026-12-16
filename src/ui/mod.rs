mod brief;
mod chat;
mod editor;
mod editor_body;
mod jobs;
mod notes;
mod page;
mod quick_find;
mod runs;
mod sidebar;
mod style;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use chrono::{Local, NaiveDate, TimeDelta};
use gpui_kit::base::Selectable;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Escape, InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::theme::Theme;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme, Icon, TitleBar, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::config::Config;
use crate::store::{Item, Job, Kind, NewItem, Patch, STAMP, Store, View};
use crate::{agent, export};
use chat::Chat;
use editor::{Editor, EditorEvent};
use sidebar::VIEWS;
use style::{icon_button, keys};

const FILING: &str = "Filing your inbox";
/// Global shortcuts live in this context: a binding with none would outrank the editor's own.
const CONTEXT: &str = "Workspace";
const JOURNAL: &str = "journal:";

actions!(notepad, [FocusCapture, ToggleSidebar, ToggleChat, ToggleBrief, QuickFind, NewNote, PrevItem, NextItem]);

pub fn run(cfg: Config, store: Store) {
    gpui_kit::application().with_assets(gpui_kit::assets::AllAssets).run(move |cx| {
        gpui_kit::init(cx);
        cx.bind_keys([
            KeyBinding::new(shortcut("n"), FocusCapture, Some(CONTEXT)),
            KeyBinding::new(shortcut("\\"), ToggleSidebar, Some(CONTEXT)),
            KeyBinding::new(shortcut("j"), ToggleChat, Some(CONTEXT)),
            KeyBinding::new(shortcut("b"), ToggleBrief, Some(CONTEXT)),
            KeyBinding::new(shortcut("k"), QuickFind, Some(CONTEXT)),
            KeyBinding::new(shortcut("shift-n"), NewNote, Some(CONTEXT)),
            KeyBinding::new("alt-up", PrevItem, Some(CONTEXT)),
            KeyBinding::new("alt-down", NextItem, Some(CONTEXT)),
            KeyBinding::new("escape", Escape, Some(editor::CONTEXT)),
            KeyBinding::new(shortcut("e"), editor::ToggleMode, Some(editor::CONTEXT)),
            KeyBinding::new(shortcut("b"), editor::Bold, Some(editor_body::BODY)),
            KeyBinding::new(shortcut("i"), editor::Italic, Some(editor_body::BODY)),
            KeyBinding::new(shortcut("shift-l"), editor::Checklist, Some(editor_body::BODY)),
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

#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Brief,
    Agent,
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
    finder: Option<Subscription>,
    capture: Entity<InputState>,
    notes_filter: Entity<InputState>,
    by_recent: bool,
    saved: Option<Task<()>>,
    chat: Entity<Chat>,
    error: Option<SharedString>,
    busy: Vec<String>,
    filing: bool,
    file_again: bool,
    file_timer: Option<Task<()>>,
    running_jobs: HashSet<i64>,
    version: i64,
    reloading: Option<Task<()>>,
    show_sidebar: bool,
    panel: Option<Panel>,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    fn new(store: Rc<Store>, cfg: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let capture = cx.new(|cx| InputState::new(window, cx).placeholder("Take a note, a task, an idea…"));
        capture.update(cx, |input, cx| input.focus(window, cx));
        let notes_filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter notes"));
        let subscriptions = vec![
            cx.subscribe_in(&notes_filter, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    if let Some(id) = this.visible_items(cx).first().map(|item| item.id) {
                        this.open(id, window, cx);
                    }
                }
                _ => cx.notify(),
            }),
            cx.subscribe_in(&capture, window, |this, _, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.capture(window, cx);
                }
            }),
            cx.observe_window_appearance(window, |_, window, cx| Theme::change(window.appearance(), Some(window), cx)),
        ];
        let poll = cx.spawn_in(window, async |this, cx| {
            for tick in 0u64.. {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let alive = this.update_in(cx, |this, window, cx| {
                    this.poll(window, cx);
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
            let welcome = include_str!("welcome.md").to_string();
            let title = "Welcome to Notepad".to_string();
            let _ =
                store.add(&NewItem { kind: Kind::Note, title, body: Some(welcome), area: None, due: None, ext: None });
        }
        let _ = store.purge_deleted_before(&(Local::now() - TimeDelta::days(30)).format(STAMP).to_string());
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
            finder: None,
            capture,
            notes_filter,
            by_recent: false,
            saved: None,
            chat,
            error: None,
            busy: Vec::new(),
            filing: false,
            file_again: false,
            file_timer: None,
            running_jobs: HashSet::new(),
            version: 0,
            reloading: None,
            show_sidebar: true,
            panel: None,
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
        let views = VIEWS.iter().map(|(_, _, view)| view.clone()).chain([View::Deleted]);
        let areas = self.areas.iter().map(|area| View::Area(area.clone()));
        self.counts =
            views.chain(areas).filter_map(|v| Some((v.clone(), self.store.count(&v, today()).ok()?))).collect();
        let jobs = self.store.jobs();
        self.jobs = self.report(jobs).unwrap_or_default();
        let briefs = self.store.list(&View::Brief, today());
        self.brief = self.report(briefs).and_then(|b| b.into_iter().next());
        cx.notify();
    }

    fn reload_soon(&mut self, cx: &mut Context<Self>) {
        self.reloading = Some(cx.spawn(async |this, cx| {
            cx.background_executor().timer(Duration::from_millis(300)).await;
            this.update(cx, |this, cx| this.reload(cx)).ok();
        }));
    }

    /// Picks up changes from other processes, such as the agent's MCP server.
    fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let version = self.store.data_version().unwrap_or_default();
        if version == self.version {
            return;
        }
        self.version = version;
        self.reload(cx);
        if let Some(editor) = self.editor.as_ref().map(|(editor, _)| editor.clone()) {
            match self.store.get(editor.read(cx).id()) {
                Ok(item) if item.deleted.is_none() => editor.update(cx, |editor, cx| editor.sync(item, window, cx)),
                _ => self.close(window, cx),
            }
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

    fn toggle(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        self.panel = (self.panel != Some(panel)).then_some(panel);
        if self.panel == Some(Panel::Agent) {
            self.chat.update(cx, |chat, cx| chat.focus(window, cx));
        }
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
                            toggle("toggle-brief", IconName::Newspaper, "Brief", self.panel == Some(Panel::Brief))
                                .on_click(cx.listener(|this, _, window, cx| this.toggle(Panel::Brief, window, cx))),
                        )
                        .child(
                            toggle("toggle-chat", IconName::Sparkles, "Agent", self.panel == Some(Panel::Agent))
                                .on_click(cx.listener(|this, _, window, cx| this.toggle(Panel::Agent, window, cx))),
                        ),
                ),
        )
    }

    fn toggle_sidebar(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.show_sidebar = !self.show_sidebar;
        cx.notify();
    }

    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.close(window, cx);
        self.reload(cx);
    }

    fn open(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.as_ref().is_some_and(|(editor, _)| editor.read(cx).id() == id) {
            return;
        }
        let item = self.store.get(id);
        let Some(item) = self.report(item) else {
            return cx.notify();
        };
        self.drop_editor(cx);
        let editor = cx.new(|cx| Editor::new(self.store.clone(), item, window, cx));
        let subscription = cx.subscribe_in(&editor, window, |this, _, event, window, cx| match event {
            EditorEvent::Changed => this.reload_soon(cx),
            EditorEvent::Closed => this.close(window, cx),
            EditorEvent::Deleted(item) => {
                let deleted = this.store.delete(item.id);
                if this.report(deleted).is_some() {
                    this.offer_undo(item.clone(), window, cx);
                }
                this.close(window, cx);
                this.reload(cx);
            }
            EditorEvent::Open(id) => this.open(*id, window, cx),
            EditorEvent::OpenTitle(title) => this.open_title(title, window, cx),
            EditorEvent::Ask { label, prompt } => {
                this.panel = Some(Panel::Agent);
                this.chat.update(cx, |chat, cx| chat.ask(label.clone(), prompt, cx));
                cx.notify();
            }
        });
        self.selected = Some(id);
        self.editor = Some((editor, subscription));
        cx.notify();
    }

    fn open_title(&mut self, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        let area = self.editor.as_ref().and_then(|(editor, _)| editor.read(cx).item.area.clone());
        let new = NewItem { kind: Kind::Note, title: title.to_string(), body: None, area, due: None, ext: None };
        let id = self.store.find_title(title).and_then(|found| found.map_or_else(|| self.store.add(&new), Ok));
        self.open_added(id, window, cx);
    }

    fn new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let area = match &self.page {
            Page::Items(View::Area(area)) => Some(area.clone()),
            _ => None,
        };
        let added =
            self.store.add(&NewItem { kind: Kind::Note, title: String::new(), body: None, area, due: None, ext: None });
        self.open_added(added, window, cx);
    }

    fn open_journal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Local::now();
        let id = self.store.ensure(&NewItem {
            kind: Kind::Note,
            title: now.format("%A %-d %B %Y").to_string(),
            body: None,
            area: Some("Journal".into()),
            due: None,
            ext: Some(format!("{JOURNAL}{}", now.format("%Y-%m-%d"))),
        });
        self.open_added(id, window, cx);
    }

    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = dirs::document_dir().or_else(dirs::home_dir).unwrap_or_default().join("Notepad");
        let exported = export::export(&self.store, &dir);
        if let Some(n) = self.report(exported) {
            let message = format!("Exported {n} {} to {}", if n == 1 { "note" } else { "notes" }, dir.display());
            window.push_notification(Notification::new().message(message).autohide(true), cx);
        }
        self.focus_capture(window, cx);
        cx.notify();
    }

    fn open_added(&mut self, id: anyhow::Result<i64>, window: &mut Window, cx: &mut Context<Self>) {
        match self.report(id) {
            Some(id) => {
                self.reload(cx);
                self.open(id, window, cx);
            }
            None => cx.notify(),
        }
    }

    /// Opens the item `by` places before or after the open one, in the order the page draws.
    fn step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.visible_items(cx);
        let next = match items.iter().position(|item| Some(item.id) == self.selected) {
            Some(ix) => ix.checked_add_signed(by).and_then(|ix| items.get(ix)),
            None => items.first(),
        };
        if let Some(id) = next.map(|item| item.id) {
            self.open(id, window, cx);
        }
    }

    fn focus_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.capture.update(cx, |input, cx| input.focus(window, cx));
    }

    fn offer_undo(&mut self, item: Item, window: &mut Window, cx: &mut Context<Self>) {
        let (store, workspace) = (self.store.clone(), cx.entity().downgrade());
        let note = Notification::new().message("Moved to Recently deleted").action(move |_, _, cx| {
            let (store, item, workspace) = (store.clone(), item.clone(), workspace.clone());
            Button::new("undo").label("Undo").on_click(cx.listener(move |note, _, window, cx| {
                let restored = store.undelete(item.id);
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

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_editor(cx);
        self.focus_capture(window, cx);
        cx.notify();
    }

    /// Lets go of the editor, discarding a note left with nothing in it.
    fn drop_editor(&mut self, cx: &mut Context<Self>) {
        let Some((editor, _)) = self.editor.take() else {
            return;
        };
        self.selected = None;
        let item = editor.read(cx).item.clone();
        let journal = item.ext.as_deref().is_some_and(|ext| ext.starts_with(JOURNAL));
        if item.kind == Kind::Note && item.body.trim().is_empty() && (journal || item.title.trim().is_empty()) {
            let purged = self.store.purge(item.id);
            self.report(purged);
            self.reload(cx);
        }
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
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title_bar = self.title_bar(cx);
        let crowded = self.editor.is_some() && self.panel.is_some() && window.viewport_size().width < px(1150.);
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &FocusCapture, window, cx| this.focus_capture(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleSidebar, window, cx| this.toggle_sidebar(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleChat, window, cx| this.toggle(Panel::Agent, window, cx)))
            .on_action(cx.listener(|this, _: &ToggleBrief, window, cx| this.toggle(Panel::Brief, window, cx)))
            .on_action(cx.listener(|this, _: &QuickFind, window, cx| this.quick_find(window, cx)))
            .on_action(cx.listener(|this, _: &NewNote, window, cx| this.new_note(window, cx)))
            .on_action(cx.listener(|this, _: &PrevItem, window, cx| this.step(-1, window, cx)))
            .on_action(cx.listener(|this, _: &NextItem, window, cx| this.step(1, window, cx)))
            .child(title_bar)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .when(self.show_sidebar && !crowded, |d| d.child(self.sidebar(cx)))
                    .child(self.page(cx))
                    .children(self.editor.as_ref().map(|(editor, _)| editor.clone()))
                    .map(|d| match self.panel {
                        Some(Panel::Brief) => d.child(self.brief_column(cx)),
                        Some(Panel::Agent) => d.child(self.chat.clone()),
                        None => d,
                    }),
            )
    }
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}
