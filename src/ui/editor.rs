use std::rc::Rc;

use chrono::NaiveDateTime;
use gpui_kit::assets::IconName;
use gpui_kit::base::Selectable;
use gpui_kit::base::input::{InputBaseState, InputModeKind};
use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState, TextareaState};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::text::TextViewState;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::editor_body::{BOLD, CHECKLIST, ITALIC};
use super::style::{EDITOR_MIN, TOGGLES, icon_button, toolbar};
use crate::markdown::wiki_links;
use crate::store::{Item, Kind, Patch, STAMP, Store};

actions!(editor, [ToggleMode, Bold, Italic, Checklist]);

pub const CONTEXT: &str = "NoteEditor";

const AI_ACTIONS: [(&str, &str); 4] = [
    (
        "Extract Tasks",
        "Read note #{id} with get_item. Add every action item in it as a task (kind task) in the same area, with a \
         due date when one is stated. Leave the note unchanged. Reply with the tasks you added.",
    ),
    (
        "Tidy Up",
        "Read note #{id} with get_item and tidy it up: fix typos and structure it with short headings, lists and \
         checklists in Markdown. Keep every fact, link and checklist state, and keep its language. Save it with \
         update_item, changing only the body. Reply with one sentence.",
    ),
    (
        "Summarize",
        "Read note #{id} with get_item and add a two or three sentence summary at the top of its body, as a \
         paragraph starting with **Summary:**. Change nothing else. Save it with update_item. Reply with the summary.",
    ),
    (
        "Suggest Title and Area",
        "Read note #{id} with get_item. Give it a short, clear title and the best fitting area (call list_areas and \
         reuse one when it fits). Save both with update_item. Reply with what you changed.",
    ),
];

pub enum EditorEvent {
    Changed,
    Closed,
    Deleted(i64),
    Open(i64),
    OpenTitle(String),
    Ask { label: String, prompt: String },
}

pub struct Editor {
    pub(super) store: Rc<Store>,
    pub(super) item: Item,
    title: Entity<InputState>,
    pub(super) body: Entity<TextareaState>,
    pub(super) text: Entity<TextViewState>,
    area: Entity<InputState>,
    due: Entity<InputState>,
    error: Option<SharedString>,
    pub(super) read: bool,
    pub(super) backlinks: Vec<Item>,
    /// The journal entry this came from: when it was written, and its words.
    words: Option<(String, String)>,
    /// Whether this is the window's first column, and its last, which leaves room for the Brief and Agent buttons.
    pub(super) first: bool,
    pub(super) last: bool,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<EditorEvent> for Editor {}

impl Editor {
    pub fn new(store: Rc<Store>, item: Item, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |value: &str, placeholder: &str, window: &mut Window, cx: &mut Context<Self>| {
            let (value, placeholder) = (value.to_string(), placeholder.to_string());
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).default_value(value))
        };
        let title = input(&item.title, "Untitled", window, cx);
        let area = input(item.area.as_deref().unwrap_or_default(), "Add an area", window, cx);
        let due = input(&due_text(&item), "Add a date (2026-12-24 18:00)", window, cx);
        let body =
            cx.new(|cx| TextareaState::new(window, cx).placeholder("Start writing…").default_value(item.body.clone()));
        let subscriptions = vec![
            save_on_change(&title, |v| Patch { title: Some(v), ..Default::default() }, window, cx),
            save_on_change(&body, |v| Patch { body: Some(v), ..Default::default() }, window, cx),
            save_on_change(&area, |v| Patch { area: Some(v), ..Default::default() }, window, cx),
            save_on_change(&due, |v| Patch { due: Some(v), ..Default::default() }, window, cx),
        ];
        let text = cx.new(|cx| TextViewState::markdown(&wiki_links(&item.body), cx).selectable(true));
        let (read, focus) = (!item.body.trim().is_empty(), cx.focus_handle());
        if item.title.trim().is_empty() {
            title.update(cx, |title, cx| title.focus(window, cx));
        } else if read {
            window.focus(&focus, cx);
        } else {
            body.update(cx, |body, cx| body.focus(window, cx));
        }
        let mut editor = Self {
            store,
            item,
            title,
            body,
            text,
            area,
            due,
            error: None,
            read,
            backlinks: Vec::new(),
            words: None,
            first: false,
            last: true,
            focus,
            _subscriptions: subscriptions,
        };
        editor.backlinks = editor.find_backlinks();
        editor.words = editor.find_words();
        editor
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
    }

    pub fn id(&self) -> i64 {
        self.item.id
    }

    /// Takes in a newer version of the item, leaving alone the field being typed in.
    pub fn sync(&mut self, item: Item, window: &mut Window, cx: &mut Context<Self>) {
        if item != self.item {
            set_if_idle(&self.title, &item.title, window, cx);
            set_if_idle(&self.area, item.area.as_deref().unwrap_or_default(), window, cx);
            set_if_idle(&self.due, &due_text(&item), window, cx);
            set_if_idle(&self.body, &item.body, window, cx);
            self.item = item;
        }
        self.backlinks = self.find_backlinks();
        self.words = self.find_words();
        cx.notify();
    }

    pub(super) fn save(&mut self, patch: Patch, cx: &mut Context<Self>) {
        match self.store.update(self.item.id, &patch) {
            Ok(item) => {
                self.item = item;
                self.error = None;
                if patch.title.is_some() {
                    self.backlinks = self.find_backlinks();
                }
            }
            Err(e) => self.error = Some(format!("{e:#}").into()),
        }
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    pub(super) fn set_mode(&mut self, read: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.read = read;
        match read {
            true => window.focus(&self.focus, cx),
            false => self.body.update(cx, |body, cx| body.focus(window, cx)),
        }
        cx.notify();
    }

    fn find_backlinks(&self) -> Vec<Item> {
        if self.item.title.trim().is_empty() {
            return Vec::new();
        }
        let links = self.store.search(&format!("[[{}]]", self.item.title)).unwrap_or_default();
        links.into_iter().filter(|item| item.id != self.item.id && item.kind != Kind::Brief).collect()
    }

    fn find_words(&self) -> Option<(String, String)> {
        let source = self.item.source.and_then(|id| self.store.get(id).ok());
        let entry = source.as_ref().unwrap_or(&self.item);
        let words = entry.entry.clone()?;
        let news = self.item.kind != Kind::Inbox && words.trim() != self.item.title.trim();
        news.then(|| (stamp(&entry.created, "%-d %b, %H:%M"), words))
    }

    fn kind_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (kind, editor) = (self.item.kind, cx.entity().downgrade());
        Button::new("kind").ghost().small().dropdown_caret(true).label(kind_label(kind)).dropdown_menu(
            move |menu, _, _| {
                [Kind::Task, Kind::Note, Kind::Event].into_iter().fold(menu, |menu, choice| {
                    let editor = editor.clone();
                    menu.item(PopupMenuItem::new(kind_label(choice)).checked(choice == kind).on_click(
                        move |_, _, cx| {
                            editor
                                .update(cx, |e, cx| e.save(Patch { kind: Some(choice), ..Default::default() }, cx))
                                .ok();
                        },
                    ))
                })
            },
        )
    }

    fn ai_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (id, editor) = (self.item.id, cx.entity().downgrade());
        icon_button("ai", IconName::Sparkles, "Ask AI").dropdown_menu(move |menu, _, _| {
            AI_ACTIONS.iter().fold(menu, |menu, &(label, prompt)| {
                let (editor, prompt) = (editor.clone(), prompt.replace("{id}", &id.to_string()));
                menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                    editor
                        .update(cx, |this, cx| {
                            let title = if this.item.title.is_empty() { "Untitled" } else { &this.item.title };
                            let label = format!("{label}: {title}");
                            cx.emit(EditorEvent::Ask { label, prompt: prompt.clone() });
                        })
                        .ok();
                }))
            })
        })
    }

    fn more_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let editor = cx.entity().downgrade();
        icon_button("more", IconName::Ellipsis, "More").dropdown_menu(move |menu, _, _| {
            let editor = editor.clone();
            menu.item(PopupMenuItem::new("Delete").icon(Icon::new(IconName::Trash)).danger().on_click(
                move |_, _, cx| {
                    editor.update(cx, |e, cx| cx.emit(EditorEvent::Deleted(e.item.id))).ok();
                },
            ))
        })
    }

    fn toolbar(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mode = ButtonGroup::new("mode")
            .outline()
            .small()
            .child(Button::new("edit").label("Edit").selected(!self.read))
            .child(Button::new("read").label("Read").selected(self.read))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, window, cx| {
                this.set_mode(clicked.contains(&1), window, cx);
            }));
        let pinned = self.item.pinned;
        let pin = icon_button("pin", IconName::Pin, if pinned { "Unpin" } else { "Pin" }).selected(pinned).on_click(
            cx.listener(move |this, _, _, cx| this.save(Patch { pinned: Some(!pinned), ..Default::default() }, cx)),
        );
        let close = icon_button("close", IconName::X, "Close  Esc")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(EditorEvent::Closed)));
        toolbar(self.first, window).child(
            h_flex()
                .w_full()
                .gap_1()
                .pl(px(8.))
                .when(self.last, |d| d.pr(TOGGLES))
                .child(mode)
                .child(div().flex_1())
                .child(pin)
                .child(self.ai_menu(cx))
                .child(self.more_menu(cx))
                .child(close),
        )
    }

    /// Type, area and date, on one line.
    fn properties(&self, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let field = |icon: IconName, input: &Entity<InputState>| {
            h_flex()
                .pl(px(8.))
                .child(Icon::new(icon).size(px(14.)).text_color(muted))
                .child(div().flex_1().min_w_0().child(Input::new(input).appearance(false).small()))
        };
        h_flex()
            .flex_wrap()
            .flex_shrink_0()
            .gap_x(px(4.))
            .ml(px(-8.))
            .child(self.kind_menu(cx))
            .child(field(IconName::Tag, &self.area).w(px(140.)))
            .child(field(IconName::Calendar, &self.due).flex_1().min_w(px(210.)))
    }

    fn you_wrote(&self, cx: &App) -> Option<Stateful<Div>> {
        let (at, words) = self.words.clone()?;
        let theme = cx.theme();
        Some(
            v_flex()
                .id("you-wrote")
                .flex_shrink_0()
                .max_h(px(132.))
                .overflow_y_scroll()
                .px(px(12.))
                .py(px(8.))
                .gap(px(2.))
                .rounded(px(8.))
                .bg(theme.muted)
                .text_size(px(13.))
                .child(div().text_size(px(11.)).text_color(theme.muted_foreground).child(format!("You wrote, {at}")))
                .child(words),
        )
    }
}

pub(super) fn stamp(at: &str, format: &str) -> String {
    NaiveDateTime::parse_from_str(at, STAMP).map_or_else(|_| at.to_string(), |t| t.format(format).to_string())
}

fn due_text(item: &Item) -> String {
    item.due.as_deref().unwrap_or_default().replace('T', " ")
}

pub(super) fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Inbox => "Not sorted yet",
        Kind::Task => "Task",
        Kind::Note => "Note",
        Kind::Event => "Event",
        Kind::Brief => "Brief",
    }
}

fn save_on_change<M: InputModeKind>(
    state: &Entity<InputBaseState<M>>,
    patch: fn(String) -> Patch,
    window: &mut Window,
    cx: &mut Context<Editor>,
) -> Subscription {
    cx.subscribe_in(state, window, move |this, state, event, _, cx| {
        if let InputEvent::Change = event {
            let value = state.read(cx).value().to_string();
            this.save(patch(value), cx);
        }
    })
}

fn set_if_idle<M: InputModeKind>(state: &Entity<InputBaseState<M>>, value: &str, window: &mut Window, cx: &mut App) {
    let idle = !state.read(cx).focus_handle(cx).is_focused(window);
    if idle && state.read(cx).value() != value {
        state.update(cx, |state, cx| state.set_value(value.to_string(), window, cx));
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let toolbar = self.toolbar(window, cx);
        let properties = self.properties(cx);
        let you_wrote = self.you_wrote(cx);
        let body = self.body_view(cx);
        let footer = self.footer(cx);
        let theme = cx.theme();
        v_flex()
            .flex_1()
            .min_w(EDITOR_MIN)
            .h_full()
            .bg(theme.background)
            .border_l_1()
            .border_color(theme.border)
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &Escape, _, cx| cx.emit(EditorEvent::Closed)))
            .on_action(cx.listener(|this, _: &ToggleMode, window, cx| this.set_mode(!this.read, window, cx)))
            .on_action(cx.listener(|this, _: &Bold, window, cx| this.format(BOLD, window, cx)))
            .on_action(cx.listener(|this, _: &Italic, window, cx| this.format(ITALIC, window, cx)))
            .on_action(cx.listener(|this, _: &Checklist, window, cx| this.format(CHECKLIST, window, cx)))
            .child(toolbar)
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .max_w(px(760.))
                    .px(px(28.))
                    .pt(px(4.))
                    .gap(px(10.))
                    .child(div().ml(px(-12.)).font_bold().child(
                        Input::new(&self.title).appearance(false).with_size(px(24.)).h(px(36.)).line_height(px(32.)),
                    ))
                    .child(properties)
                    .children(self.error.clone().map(|e| div().text_size(px(12.)).text_color(theme.link).child(e)))
                    .children(you_wrote)
                    .child(div().h_px().flex_shrink_0().bg(theme.border))
                    .child(body),
            )
            .child(footer)
    }
}
