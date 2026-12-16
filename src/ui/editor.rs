use std::rc::Rc;

use chrono::NaiveDateTime;
use gpui_kit::assets::IconName;
use gpui_kit::base::input::{InputBaseState, InputModeKind};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::style::icon_button;
use crate::store::{Item, Kind, Patch, STAMP, Store};

pub enum EditorEvent {
    Changed,
    Closed,
    Deleted(Item),
}

pub struct Editor {
    store: Rc<Store>,
    item: Item,
    title: Entity<InputState>,
    body: Entity<TextareaState>,
    area: Entity<InputState>,
    due: Entity<InputState>,
    error: Option<SharedString>,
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
        let due_text = item.due.as_deref().unwrap_or_default().replace('T', " ");
        let due = input(&due_text, "Add a date (2026-12-24 18:00)", window, cx);
        let body =
            cx.new(|cx| TextareaState::new(window, cx).placeholder("Start writing…").default_value(item.body.clone()));
        let subscriptions = vec![
            save_on_change(&title, |v| Patch { title: Some(v), ..Default::default() }, window, cx),
            save_on_change(&body, |v| Patch { body: Some(v), ..Default::default() }, window, cx),
            save_on_change(&area, |v| Patch { area: Some(v), ..Default::default() }, window, cx),
            save_on_change(&due, |v| Patch { due: Some(v), ..Default::default() }, window, cx),
        ];
        body.update(cx, |body, cx| body.focus(window, cx));
        Self { store, item, title, body, area, due, error: None, _subscriptions: subscriptions }
    }

    fn save(&mut self, patch: Patch, cx: &mut Context<Self>) {
        match self.store.update(self.item.id, &patch) {
            Ok(item) => {
                self.item = item;
                self.error = None;
            }
            Err(e) => self.error = Some(format!("{e:#}").into()),
        }
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        match self.store.delete(self.item.id) {
            Ok(()) => cx.emit(EditorEvent::Deleted(self.item.clone())),
            Err(e) => self.error = Some(format!("{e:#}").into()),
        }
        cx.notify();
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

    fn more_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let editor = cx.entity().downgrade();
        icon_button("more", IconName::Ellipsis, "More").dropdown_menu(move |menu, _, _| {
            let editor = editor.clone();
            menu.item(PopupMenuItem::new("Delete").icon(Icon::new(IconName::Trash)).danger().on_click(
                move |_, _, cx| {
                    editor.update(cx, |e, cx| e.delete(cx)).ok();
                },
            ))
        })
    }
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
        let edited = NaiveDateTime::parse_from_str(&self.item.updated, STAMP)
            .map_or_else(|_| self.item.updated.clone(), |t| t.format("Edited %-d %b, %H:%M").to_string());
        let kind_menu = self.kind_menu(cx);
        let more_menu = self.more_menu(cx);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let close = icon_button("close", IconName::X, "Close")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(EditorEvent::Closed)));
        v_flex()
            .flex_1()
            .min_w(px(300.))
            .h_full()
            .border_l_1()
            .border_color(theme.border)
            .on_action(cx.listener(|_, _: &Escape, _, cx| cx.emit(EditorEvent::Closed)))
            .child(
                h_flex()
                    .h_10()
                    .px_4()
                    .gap_1()
                    .child(div().flex_1().text_xs().text_color(muted).child(edited))
                    .child(more_menu)
                    .child(close),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .max_w(px(720.))
                    .px_8()
                    .pt_2()
                    .pb_6()
                    .gap_3()
                    .child(div().font_semibold().child(Input::new(&self.title).appearance(false).with_size(px(25.))))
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
                    .child(div().flex_1().min_h_0().child(Textarea::new(&self.body).appearance(false).h_full())),
            )
    }
}
