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
use super::style::icon_button;
use crate::markdown::wiki_links;
use crate::store::{Item, Kind, Patch, STAMP, Store};

actions!(editor, [ToggleMode, Bold, Italic, Checklist]);

pub const CONTEXT: &str = "NoteEditor";

const AI_ACTIONS: [(&str, &str); 4] = [
    (
        "Extract tasks",
        "Read note #{id} with get_item. Add every action item in it as a task (kind task) in the same area, with a \
         due date when one is stated. Leave the note unchanged. Reply with the tasks you added.",
    ),
    (
        "Tidy up",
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
        "Suggest title and area",
        "Read note #{id} with get_item. Give it a short, clear title and the best fitting area (call list_areas and \
         reuse one when it fits). Save both with update_item. Reply with what you changed.",
    ),
];

pub enum EditorEvent {
    Changed,
    Closed,
    Deleted(Item),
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
            focus,
            _subscriptions: subscriptions,
        };
        editor.backlinks = editor.find_backlinks();
        editor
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

    fn kind_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (kind, editor) = (self.item.kind, cx.entity().downgrade());
        Button::new("kind").ghost().small().label(kind_label(kind)).dropdown_menu(move |menu, _, _| {
            [Kind::Task, Kind::Note, Kind::Event].into_iter().fold(menu, |menu, choice| {
                let editor = editor.clone();
                menu.item(PopupMenuItem::new(kind_label(choice)).checked(choice == kind).on_click(move |_, _, cx| {
                    editor.update(cx, |e, cx| e.save(Patch { kind: Some(choice), ..Default::default() }, cx)).ok();
                }))
            })
        })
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
                    editor.update(cx, |e, cx| cx.emit(EditorEvent::Deleted(e.item.clone()))).ok();
                },
            ))
        })
    }

    fn top_bar(&mut self, cx: &mut Context<Self>) -> Div {
        let edited = NaiveDateTime::parse_from_str(&self.item.updated, STAMP)
            .map_or_else(|_| self.item.updated.clone(), |t| t.format("Edited %-d %b, %H:%M").to_string());
        let mode = ButtonGroup::new("mode")
            .outline()
            .xsmall()
            .child(Button::new("edit").label("Edit").selected(!self.read))
            .child(Button::new("read").label("Read").selected(self.read))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, window, cx| {
                this.set_mode(clicked.contains(&1), window, cx);
            }));
        let pinned = self.item.pinned;
        let pin = icon_button("pin", IconName::Pin, if pinned { "Unpin" } else { "Pin" }).selected(pinned).on_click(
            cx.listener(move |this, _, _, cx| this.save(Patch { pinned: Some(!pinned), ..Default::default() }, cx)),
        );
        let close = icon_button("close", IconName::X, "Close")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(EditorEvent::Closed)));
        h_flex()
            .h_10()
            .px_4()
            .gap_1()
            .child(div().flex_1().truncate().text_xs().text_color(cx.theme().muted_foreground).child(edited))
            .child(mode)
            .child(pin)
            .child(self.ai_menu(cx))
            .child(self.more_menu(cx))
            .child(close)
    }
}

fn due_text(item: &Item) -> String {
    item.due.as_deref().unwrap_or_default().replace('T', " ")
}

fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Inbox => "Not filed yet",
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

fn property(icon: IconName, label: &str, value: impl IntoElement, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .h_8()
        .gap_2()
        .child(
            h_flex()
                .w(px(96.))
                .flex_shrink_0()
                .gap_2()
                .text_xs()
                .text_color(muted)
                .child(Icon::new(icon).size_3p5())
                .child(label.to_string()),
        )
        .child(h_flex().flex_1().min_w_0().child(value))
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let top_bar = self.top_bar(cx);
        let kind_menu = self.kind_menu(cx);
        let body = self.body_view(cx);
        let footer = self.footer(cx);
        let theme = cx.theme();
        v_flex()
            .flex_1()
            .min_w(px(300.))
            .h_full()
            .border_l_1()
            .border_color(theme.border)
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &Escape, _, cx| cx.emit(EditorEvent::Closed)))
            .on_action(cx.listener(|this, _: &ToggleMode, window, cx| this.set_mode(!this.read, window, cx)))
            .on_action(cx.listener(|this, _: &Bold, window, cx| this.format(BOLD, window, cx)))
            .on_action(cx.listener(|this, _: &Italic, window, cx| this.format(ITALIC, window, cx)))
            .on_action(cx.listener(|this, _: &Checklist, window, cx| this.format(CHECKLIST, window, cx)))
            .child(top_bar)
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .max_w(px(720.))
                    .px_8()
                    .pt_2()
                    .gap_3()
                    .child(div().font_semibold().child(
                        Input::new(&self.title).appearance(false).with_size(px(25.)).h(px(34.)).line_height(px(30.)),
                    ))
                    .child(
                        v_flex()
                            .child(property(IconName::Shapes, "Type", kind_menu, cx))
                            .child(property(
                                IconName::Tag,
                                "Area",
                                Input::new(&self.area).appearance(false).small(),
                                cx,
                            ))
                            .child(property(
                                IconName::Calendar,
                                "Due",
                                Input::new(&self.due).appearance(false).small(),
                                cx,
                            ))
                            .children(
                                self.error.clone().map(|e| div().pt_1().text_xs().text_color(theme.link).child(e)),
                            ),
                    )
                    .child(div().h_px().bg(theme.border))
                    .child(body),
            )
            .child(footer)
    }
}
