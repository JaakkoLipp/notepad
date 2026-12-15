mod editor;

use std::rc::Rc;
use std::time::Duration;

use chrono::{Local, NaiveDate};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::theme::{Theme, ThemeSet};
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::config::Config;
use editor::{Editor, EditorEvent};
use crate::store::{Item, Kind, NewItem, Store, View};

actions!(notepad, [FocusCapture, ToggleSidebar]);

const VIEWS: usize = 5;

pub fn run(cfg: Config, store: Store) {
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        cx.bind_keys([
            KeyBinding::new(shortcut("n"), FocusCapture, None),
            KeyBinding::new(shortcut("\\"), ToggleSidebar, None),
        ]);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1100.), px(720.)), cx)),
            titlebar: Some(TitlebarOptions { title: Some("Notepad".into()), ..Default::default() }),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            apply_theme(window, cx);
            cx.new(|cx| Workspace::new(Rc::new(store), cfg, window, cx))
        })
        .detach_and_log_err(cx);
    });
}

fn shortcut(key: &str) -> &'static str {
    format!("{}-{key}", if cfg!(target_os = "macos") { "cmd" } else { "ctrl" }).leak()
}

fn apply_theme(window: &mut Window, cx: &mut App) {
    let set: ThemeSet = serde_json::from_str(include_str!("theme.json")).expect("valid theme.json");
    let [light, dark]: [_; 2] = set.themes.try_into().expect("a light and a dark theme");
    let theme = Theme::global_mut(cx);
    theme.light_theme = Rc::new(light);
    theme.dark_theme = Rc::new(dark);
    Theme::change(window.appearance(), Some(window), cx);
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
    selected: Option<i64>,
    editor: Option<(Entity<Editor>, Subscription)>,
    capture: Entity<InputState>,
    status: SharedString,
    version: i64,
    show_sidebar: bool,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    fn new(store: Rc<Store>, cfg: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let capture = cx.new(|cx| InputState::new(window, cx).placeholder("Dump anything…"));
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
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let mut workspace = Self {
            store,
            cfg,
            page: Page::Items(View::Today),
            items: Vec::new(),
            areas: Vec::new(),
            selected: None,
            editor: None,
            capture,
            status: SharedString::default(),
            version: 0,
            show_sidebar: true,
            _poll: poll,
            _subscriptions: subscriptions,
        };
        workspace.reload(cx);
        workspace
    }

    fn report<T>(&mut self, result: anyhow::Result<T>) -> Option<T> {
        result.map_err(|e| self.status = format!("{e:#}").into()).ok()
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        if let Page::Items(view) = &self.page {
            let items = self.store.list(view, today());
            self.items = self.report(items).unwrap_or_default();
        }
        let areas = self.store.areas();
        self.areas = self.report(areas).unwrap_or_default();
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
        self.report(added);
        self.capture.update(cx, |input, cx| input.set_value("", window, cx));
        self.reload(cx);
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.close(cx);
        self.reload(cx);
    }

    fn open(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        let editor = cx.new(|cx| Editor::new(self.store.clone(), item, window, cx));
        let subscription = cx.subscribe(&editor, |this, _, event, cx| match event {
            EditorEvent::Changed => this.reload(cx),
            EditorEvent::Closed => this.close(cx),
        });
        self.selected = Some(id);
        self.editor = Some((editor, subscription));
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        self.editor = None;
        cx.notify();
    }

    fn set_done(&mut self, id: i64, done: bool, cx: &mut Context<Self>) {
        let updated = self.store.update(id, &crate::store::Patch { done: Some(done), ..Default::default() });
        self.report(updated);
        self.reload(cx);
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let views = [
            ("Today", View::Today),
            ("Upcoming", View::Upcoming),
            ("Inbox", View::Inbox),
            ("Notes", View::Notes),
            ("Tasks", View::Tasks),
        ];
        let mut entries: Vec<(String, Page)> =
            views.into_iter().map(|(label, view)| (label.to_string(), Page::Items(view))).collect();
        entries.extend(self.areas.iter().map(|a| (a.clone(), Page::Items(View::Area(a.clone())))));
        entries.push(("Jobs".into(), Page::Jobs));
        let mut navs: Vec<_> =
            entries.into_iter().enumerate().map(|(ix, (label, page))| self.nav(ix, label, page, cx)).collect();
        let jobs = navs.pop();
        let areas = navs.split_off(VIEWS);
        v_flex()
            .w(px(200.))
            .h_full()
            .p_3()
            .gap_1()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().sidebar_border)
            .children(navs)
            .when(!areas.is_empty(), |d| d.child(heading("Areas", cx)).children(areas))
            .child(div().flex_1())
            .children(jobs)
    }

    fn nav(&self, ix: usize, label: String, page: Page, cx: &mut Context<Self>) -> Stateful<Div> {
        let active = self.page == page;
        div()
            .id(("nav", ix))
            .px_3()
            .py_1()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|d| d.bg(cx.theme().sidebar_accent))
            .when(active, |d| d.bg(cx.theme().sidebar_accent))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| this.go(page.clone(), cx)))
    }

    fn list(&self, cx: &mut Context<Self>) -> AnyElement {
        let Page::Items(view) = &self.page else {
            return div().into_any_element();
        };
        let today = today();
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut group = None;
        for (ix, item) in self.items.iter().enumerate() {
            let key = group_of(view, item, today);
            if key.is_some() && key != group {
                rows.push(heading(key.clone().unwrap_or_default(), cx).into_any_element());
                group = key;
            }
            let due = item.due.as_deref().map(|due| match view {
                View::Upcoming => due.split_once('T').map(|(_, time)| time.to_string()).unwrap_or_default(),
                _ => when(due, today),
            });
            rows.push(self.row(ix, item, due, cx).into_any_element());
        }
        let empty = match view {
            View::Inbox => "Inbox is clear.",
            View::Today => "Nothing due today.",
            View::Upcoming => "Nothing in the next two weeks.",
            View::Notes => "No notes yet.",
            View::Tasks => "No open tasks.",
            View::Brief | View::Area(_) => "Nothing here.",
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .px_4()
            .py_3()
            .gap_1()
            .overflow_y_scrollbar()
            .when(rows.is_empty(), |d| d.child(div().m_auto().text_color(cx.theme().muted_foreground).child(empty)))
            .children(rows)
            .into_any_element()
    }

    fn row(&self, ix: usize, item: &Item, due: Option<String>, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = item.id;
        let muted = cx.theme().muted_foreground;
        let preview = item.body.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().to_string();
        h_flex()
            .id(("item", ix))
            .px_3()
            .py_2()
            .gap_3()
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|d| d.bg(cx.theme().muted))
            .when(self.selected == Some(id), |d| d.bg(cx.theme().accent))
            .child(div().w_4().when(item.kind == Kind::Task, |d| {
                d.child(
                    Checkbox::new(("done", ix))
                        .checked(item.done)
                        .on_click(cx.listener(move |this, done: &bool, _, cx| this.set_done(id, *done, cx))),
                )
            }))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(item.title.clone()))
                    .when(!preview.is_empty(), |d| d.child(div().text_xs().text_color(muted).truncate().child(preview))),
            )
            .children(due.map(|due| div().text_xs().text_color(muted).child(due)))
            .on_click(cx.listener(move |this, _, window, cx| this.open(id, window, cx)))
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(cx.listener(|this, _: &FocusCapture, window, cx| {
                this.capture.update(cx, |input, cx| input.focus(window, cx))
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                this.show_sidebar = !this.show_sidebar;
                cx.notify();
            }))
            .child(
                h_flex()
                    .px_4()
                    .py_3()
                    .gap_3()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(div().flex_1().child(Input::new(&self.capture)))
                    .child(div().text_xs().text_color(theme.muted_foreground).child(self.status.clone())),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .when(self.show_sidebar, |d| d.child(self.sidebar(cx)))
                    .child(self.list(cx))
                    .children(self.editor.as_ref().map(|(editor, _)| editor.clone())),
            )
    }
}

fn heading(text: impl Into<SharedString>, cx: &App) -> Div {
    div().pt_4().pb_1().px_3().text_xs().text_color(cx.theme().muted_foreground).child(text.into())
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn group_of(view: &View, item: &Item, today: NaiveDate) -> Option<String> {
    match view {
        View::Notes | View::Tasks => Some(item.area.clone().unwrap_or_else(|| "No area".into())),
        View::Upcoming => item.due.as_deref().map(|due| day(&due[..10], today)),
        _ => None,
    }
}

fn day(date: &str, today: NaiveDate) -> String {
    match date.parse::<NaiveDate>() {
        Ok(d) if d == today => "Today".into(),
        Ok(d) if d == today.succ_opt().unwrap_or(d) => "Tomorrow".into(),
        Ok(d) => d.format("%a %-d %b").to_string(),
        Err(_) => date.into(),
    }
}

fn when(due: &str, today: NaiveDate) -> String {
    match due.split_once('T') {
        Some((date, time)) => format!("{} {time}", day(date, today)),
        None => day(due, today),
    }
}
