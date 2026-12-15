use std::rc::Rc;

use gpui_kit::base::input::{InputBaseState, InputModeKind};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::store::{Item, Patch, Store};

pub enum EditorEvent {
    Changed,
    Closed,
}

pub struct Editor {
    store: Rc<Store>,
    id: i64,
    title: Entity<InputState>,
    body: Entity<TextareaState>,
    area: Entity<InputState>,
    due: Entity<InputState>,
    error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<EditorEvent> for Editor {}

impl Editor {
    pub fn new(store: Rc<Store>, item: &Item, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let title = cx.new(|cx| InputState::new(window, cx).default_value(item.title.clone()));
        let body = cx.new(|cx| TextareaState::new(window, cx).placeholder("Write…").default_value(item.body.clone()));
        let area = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Area").default_value(item.area.clone().unwrap_or_default())
        });
        let due = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Due: 2026-12-24 18:00").default_value(item.due.clone().unwrap_or_default())
        });
        let subscriptions = vec![
            save_on_change(&title, |v| Patch { title: Some(v), ..Default::default() }, window, cx),
            save_on_change(&body, |v| Patch { body: Some(v), ..Default::default() }, window, cx),
            save_on_change(&area, |v| Patch { area: Some(v), ..Default::default() }, window, cx),
            save_on_change(&due, |v| Patch { due: Some(v), ..Default::default() }, window, cx),
        ];
        body.update(cx, |body, cx| body.focus(window, cx));
        Self { store, id: item.id, title, body, area, due, error: None, _subscriptions: subscriptions }
    }

    fn save(&mut self, patch: Patch, cx: &mut Context<Self>) {
        self.error = self.store.update(self.id, &patch).err().map(|e| format!("{e:#}").into());
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        match self.store.delete(self.id) {
            Ok(()) => cx.emit(EditorEvent::Closed),
            Err(e) => self.error = Some(format!("{e:#}").into()),
        }
        cx.emit(EditorEvent::Changed);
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

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .w(px(420.))
            .h_full()
            .p_4()
            .gap_3()
            .border_l_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.title)))
                    .child(Button::new("close").ghost().label("Close").on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(EditorEvent::Closed);
                    }))),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(div().w(px(140.)).child(Input::new(&self.area)))
                    .child(div().flex_1().child(Input::new(&self.due))),
            )
            .children(self.error.clone().map(|e| div().text_xs().text_color(theme.muted_foreground).child(e)))
            .child(div().flex_1().min_h_0().child(Textarea::new(&self.body).h_full()))
            .child(
                h_flex().justify_end().child(
                    Button::new("delete")
                        .ghost()
                        .label("Delete")
                        .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
                ),
            )
    }
}
