mod brief;
mod chat;
mod composer;
mod editor;
mod editor_body;
mod jobs;
mod journal;
mod menus;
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
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::theme::Theme;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme, TitleBar, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::config::Config;
use crate::store::{Entry, Item, JOURNAL, Job, Kind, NewItem, Patch, STAMP, Store, View};
use crate::{agent, export};
use chat::Chat;
use composer::{Composer, Submit};
use editor::{Editor, EditorEvent};
use style::{EDITOR_MIN, LIST, PAGE_MIN, PANEL_MIN, SIDEBAR, TOOLBAR, icon_button, keys};

const SORTING: &str = "Sorting your journal";
/// How many journal entries are shown at first, and added by Show Earlier.
const ENTRIES: usize = 100;

actions!(
    notepad,
    [
        NewEntry,
        NewNote,
        TodaysNote,
        SortNow,
        Export,
        QuickFind,
        GoJournal,
        GoToday,
        GoUpcoming,
        GoTasks,
        GoNotes,
        ToggleSidebar,
        ToggleChat,
        ToggleBrief,
        PrevItem,
        NextItem
    ]
);

pub fn run(cfg: Config, store: Store) {
    gpui_kit::application().with_assets(gpui_kit::assets::AllAssets).run(move |cx| {
        gpui_kit::init(cx);
        menus::init(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1180.), px(780.)), cx)),
            window_min_size: Some(size(px(720.), px(480.))),
            window_background: style::window_background(),
            titlebar: Some(TitlebarOptions {
                title: Some("Notepad".into()),
                traffic_light_position: Some(style::TRAFFIC_LIGHTS),
                ..TitleBar::title_bar_options()
            }),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            style::apply_theme(window, cx);
            cx.new(|cx| Workspace::new(Rc::new(store), cfg, window, cx))
        })
        .detach_and_log_err(cx);
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Brief,
    Agent,
}

#[derive(Clone, PartialEq)]
enum Page {
    Journal,
    Items(View),
    Jobs,
}

pub struct Workspace {
    store: Rc<Store>,
    cfg: Config,
    page: Page,
    /// What the page lists, in order.
    items: Vec<Item>,
    entries: Vec<Entry>,
    entries_shown: usize,
    areas: Vec<String>,
    counts: HashMap<View, usize>,
    jobs: Vec<Job>,
    brief: Option<Item>,
    selected: Option<i64>,
    editor: Option<(Entity<Editor>, Subscription)>,
    finder: Option<Subscription>,
    composer: Entity<Composer>,
    notes_filter: Entity<InputState>,
    by_recent: bool,
    chat: Entity<Chat>,
    error: Option<SharedString>,
    busy: Vec<String>,
    sorting: bool,
    sort_again: bool,
    sort_timer: Option<Task<()>>,
    running_jobs: HashSet<i64>,
    version: i64,
    reloading: Option<Task<()>>,
    show_sidebar: bool,
    panel: Option<Panel>,
    focus: FocusHandle,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    fn new(store: Rc<Store>, cfg: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let composer = cx.new(|cx| Composer::new(store.clone(), cfg.cli.name(), window, cx));
        composer.update(cx, |composer, cx| composer.focus(window, cx));
        let notes_filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter Notes"));
        let subscriptions = vec![
            cx.subscribe_in(&notes_filter, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    if let Some(id) = this.visible_items(cx).first().map(|item| item.id) {
                        this.open(id, window, cx);
                    }
                }
                _ => cx.notify(),
            }),
            cx.subscribe_in(&composer, window, |this, _, Submit(text), window, cx| this.add_entry(text, window, cx)),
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
            let _ = store.add(&NewItem { kind: Kind::Note, title, body: Some(welcome), ..Default::default() });
        }
        let _ = store.purge_deleted_before(&(Local::now() - TimeDelta::days(30)).format(STAMP).to_string());
        let chat = cx.new(|cx| Chat::new(cfg.clone(), window, cx));
        let mut workspace = Self {
            store,
            cfg,
            page: Page::Journal,
            items: Vec::new(),
            entries: Vec::new(),
            entries_shown: ENTRIES,
            areas: Vec::new(),
            counts: HashMap::new(),
            jobs: Vec::new(),
            brief: None,
            selected: None,
            editor: None,
            finder: None,
            composer,
            notes_filter,
            by_recent: false,
            chat,
            error: None,
            busy: Vec::new(),
            sorting: false,
            sort_again: false,
            sort_timer: None,
            running_jobs: HashSet::new(),
            version: 0,
            reloading: None,
            show_sidebar: true,
            panel: None,
            focus: cx.focus_handle(),
            _poll: poll,
            _subscriptions: subscriptions,
        };
        workspace.reload(cx);
        if workspace.store.list(&View::Inbox, today()).is_ok_and(|inbox| !inbox.is_empty()) {
            workspace.arm_sorting(cx);
        }
        workspace
    }

    fn report<T>(&mut self, result: anyhow::Result<T>) -> Option<T> {
        result.map_err(|e| self.error = Some(format!("{e:#}").into())).ok()
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        match &self.page {
            Page::Journal => {
                let entries = self.store.journal(self.entries_shown);
                self.entries = self.report(entries).unwrap_or_default();
                let items = self.entries.iter().flat_map(|e| [&e.item].into_iter().chain(&e.split));
                self.items = items.filter(|item| item.deleted.is_none()).cloned().collect();
            }
            Page::Items(view) => {
                let items = self.store.list(view, today());
                self.items = self.report(items).unwrap_or_default();
            }
            Page::Jobs => self.items.clear(),
        }
        let areas = self.store.areas();
        self.areas = self.report(areas).unwrap_or_default();
        let views = [View::Inbox, View::Today, View::Upcoming, View::Tasks, View::Notes, View::Deleted].into_iter();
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

    fn add_entry(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let added = self.store.add(&NewItem::entry(text));
        if self.report(added).is_none() {
            return cx.notify();
        }
        self.composer.update(cx, |composer, cx| composer.clear(window, cx));
        if window.has_active_dialog(cx) {
            window.close_dialog(cx);
            window.push_notification(Notification::new().message("Added to your journal").autohide(true), cx);
        }
        self.reload(cx);
        self.arm_sorting(cx);
    }

    /// Puts the cursor in the writing area, opening it in a sheet when the page has none.
    fn new_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let composer = self.composer.clone();
        if self.page != Page::Journal && !window.has_active_dialog(cx) {
            let composer = composer.clone();
            window.open_dialog(cx, move |dialog, _, _| {
                // The writing area is the sheet, so the dialog around it is invisible.
                let clear = transparent_black();
                dialog.w(px(560.)).p_0().close_button(false).bg(clear).border_0().shadow_none().child(composer.clone())
            });
        }
        composer.update(cx, |composer, cx| composer.focus(window, cx));
    }

    fn sort_now(&mut self, cx: &mut Context<Self>) {
        self.sort_timer = None;
        if self.count(&View::Inbox) > 0 && !self.sorting {
            self.sort_journal(cx);
        }
    }

    fn count(&self, view: &View) -> usize {
        self.counts.get(view).copied().unwrap_or_default()
    }

    fn toggle(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        self.panel = (self.panel != Some(panel)).then_some(panel);
        match (self.panel, &self.editor) {
            (Some(Panel::Agent), _) => self.chat.update(cx, |chat, cx| chat.focus(window, cx)),
            // The closed panel may have had the focus, and without one no shortcut works.
            (None, Some((editor, _))) => editor.update(cx, |editor, cx| editor.focus(window, cx)),
            (None, None) => self.rest_focus(window, cx),
            _ => {}
        }
        cx.notify();
    }

    /// The Brief and Agent buttons, at the right end of the last column's toolbar.
    fn toggles(&self, cx: &mut Context<Self>) -> Div {
        let brief = icon_button("toggle-brief", IconName::Newspaper, &format!("Morning Brief  {}", keys("B")))
            .selected(self.panel == Some(Panel::Brief))
            .on_click(cx.listener(|this, _, window, cx| this.toggle(Panel::Brief, window, cx)));
        let agent =
            icon_button("toggle-chat", IconName::Sparkles, &format!("Ask {}  {}", self.cfg.cli.name(), keys("J")))
                .selected(self.panel == Some(Panel::Agent))
                .on_click(cx.listener(|this, _, window, cx| this.toggle(Panel::Agent, window, cx)));
        h_flex().absolute().top_0().right(px(12.)).h(TOOLBAR).gap_1().child(brief).child(agent)
    }

    fn toggle_sidebar(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.show_sidebar = !self.show_sidebar;
        cx.notify();
    }

    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.entries_shown = ENTRIES;
        self.close(window, cx);
        self.reload(cx);
    }

    fn show_earlier(&mut self, cx: &mut Context<Self>) {
        self.entries_shown += ENTRIES;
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
            EditorEvent::Deleted(id) => this.delete(vec![*id], window, cx),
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

    fn delete(&mut self, ids: Vec<i64>, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_some_and(|id| ids.contains(&id)) {
            self.close(window, cx);
        }
        let deleted = ids.iter().try_for_each(|&id| self.store.delete(id));
        if self.report(deleted).is_some() {
            self.offer_undo(ids, window, cx);
        }
        self.reload(cx);
    }

    fn open_title(&mut self, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        let area = self.editor.as_ref().and_then(|(editor, _)| editor.read(cx).item.area.clone());
        let new = NewItem { kind: Kind::Note, title: title.to_string(), area, ..Default::default() };
        let id = self.store.find_title(title).and_then(|found| found.map_or_else(|| self.store.add(&new), Ok));
        self.open_added(id, window, cx);
    }

    fn new_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let area = match &self.page {
            Page::Items(View::Area(area)) => Some(area.clone()),
            _ => None,
        };
        let added = self.store.add(&NewItem { kind: Kind::Note, title: String::new(), area, ..Default::default() });
        self.open_added(added, window, cx);
    }

    fn open_journal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Local::now();
        let id = self.store.ensure(&NewItem {
            kind: Kind::Note,
            title: now.format("%A %-d %B %Y").to_string(),
            area: Some("Journal".into()),
            ext: Some(format!("{JOURNAL}{}", now.format("%Y-%m-%d"))),
            ..Default::default()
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
        self.rest_focus(window, cx);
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

    /// Focuses what the page offers to type in, or the page itself.
    fn rest_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.page {
            Page::Journal => self.composer.update(cx, |composer, cx| composer.focus(window, cx)),
            _ => window.focus(&self.focus, cx),
        }
    }

    fn offer_undo(&mut self, ids: Vec<i64>, window: &mut Window, cx: &mut Context<Self>) {
        let (store, workspace) = (self.store.clone(), cx.entity().downgrade());
        let note = Notification::new().message("Moved to Recently Deleted").action(move |_, _, cx| {
            let (store, ids, workspace) = (store.clone(), ids.clone(), workspace.clone());
            Button::new("undo").label("Undo").on_click(cx.listener(move |note, _, window, cx| {
                let restored = ids.iter().try_for_each(|&id| store.undelete(id));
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
        self.rest_focus(window, cx);
        cx.notify();
    }

    /// Lets go of the editor, discarding a note left with nothing in it.
    fn drop_editor(&mut self, cx: &mut Context<Self>) {
        let Some((editor, _)) = self.editor.take() else {
            return;
        };
        self.selected = None;
        let discarded = self.store.discard_if_blank(editor.read(cx).id());
        if self.report(discarded) == Some(true) {
            self.reload(cx);
        }
    }

    fn set_done(&mut self, id: i64, done: bool, cx: &mut Context<Self>) {
        let updated = self.store.update(id, &Patch { done: Some(done), ..Default::default() });
        if let Some(updated) = self.report(updated) {
            let journal = self.entries.iter_mut().flat_map(|e| [&mut e.item].into_iter().chain(&mut e.split));
            for item in self.items.iter_mut().chain(journal).filter(|i| i.id == id) {
                *item = updated.clone();
            }
        }
        cx.notify();
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // When the columns don't all fit, the sidebar steps aside first, then the list beside an open item.
        let (room, open, panel) = (window.viewport_size().width, self.editor.is_some(), self.panel.is_some());
        let panel = if panel { PANEL_MIN } else { px(0.) };
        let columns = panel + if open { LIST + EDITOR_MIN } else { PAGE_MIN };
        let sidebar = self.show_sidebar && room >= columns + SIDEBAR;
        let page = !open || room >= columns;
        self.composer.update(cx, |composer, _| composer.narrow = open);
        if let Some((editor, _)) = &self.editor {
            let last = self.panel.is_none();
            editor.update(cx, |editor, _| (editor.first, editor.last) = (!page, last));
        }
        let own_buttons = matches!(window.window_decorations(), Decorations::Client { .. });
        v_flex()
            .size_full()
            .text_color(cx.theme().foreground)
            .key_context(menus::WINDOW)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &NewEntry, window, cx| this.new_entry(window, cx)))
            .on_action(cx.listener(|this, _: &NewNote, window, cx| this.new_note(window, cx)))
            .on_action(cx.listener(|this, _: &TodaysNote, window, cx| this.open_journal(window, cx)))
            .on_action(cx.listener(|this, _: &SortNow, _, cx| this.sort_now(cx)))
            .on_action(cx.listener(|this, _: &Export, window, cx| this.export(window, cx)))
            .on_action(cx.listener(|this, _: &QuickFind, window, cx| this.quick_find(window, cx)))
            .on_action(cx.listener(|this, _: &GoJournal, window, cx| this.go(Page::Journal, window, cx)))
            .on_action(cx.listener(|this, _: &GoToday, window, cx| this.go(Page::Items(View::Today), window, cx)))
            .on_action(cx.listener(|this, _: &GoUpcoming, window, cx| this.go(Page::Items(View::Upcoming), window, cx)))
            .on_action(cx.listener(|this, _: &GoTasks, window, cx| this.go(Page::Items(View::Tasks), window, cx)))
            .on_action(cx.listener(|this, _: &GoNotes, window, cx| this.go(Page::Items(View::Notes), window, cx)))
            .on_action(cx.listener(|this, _: &ToggleSidebar, window, cx| this.toggle_sidebar(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleChat, window, cx| this.toggle(Panel::Agent, window, cx)))
            .on_action(cx.listener(|this, _: &ToggleBrief, window, cx| this.toggle(Panel::Brief, window, cx)))
            .on_action(cx.listener(|this, _: &PrevItem, window, cx| this.step(-1, window, cx)))
            .on_action(cx.listener(|this, _: &NextItem, window, cx| this.step(1, window, cx)))
            .when(own_buttons, |d| d.child(TitleBar::new()))
            .child(
                h_flex()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .when(sidebar, |d| d.child(self.sidebar(window, cx)))
                    .when(page, |d| d.child(self.page(!sidebar, window, cx)))
                    .children(self.editor.as_ref().map(|(editor, _)| editor.clone()))
                    .map(|d| match self.panel {
                        Some(Panel::Brief) => d.child(self.brief_column(window, cx)),
                        Some(Panel::Agent) => d.child(self.chat.clone()),
                        None => d,
                    })
                    .child(self.toggles(cx)),
            )
    }
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}
