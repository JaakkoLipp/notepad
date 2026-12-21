use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::Disableable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::style::keys;
use crate::store::Store;

/// Asks for the text to be added to the journal.
pub struct Submit(pub String);

/// The writing area. What is typed is saved as a draft until it is added.
pub struct Composer {
    store: Rc<Store>,
    /// Who sorts the entries: Claude or Codex.
    sorter: &'static str,
    input: Entity<TextareaState>,
    pub(super) narrow: bool,
    _subscription: Subscription,
}

impl EventEmitter<Submit> for Composer {}

impl Composer {
    pub fn new(store: Rc<Store>, sorter: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let draft = store.draft().unwrap_or_default();
        let input = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder("What's on your mind?").auto_grow(4, 16).default_value(draft)
        });
        let subscription = cx.subscribe_in(&input, window, |this, _, event, _, cx| match event {
            InputEvent::Change => {
                let _ = this.store.set_draft(&this.input.read(cx).value());
                cx.notify();
            }
            InputEvent::PressEnter { secondary: true, .. } => this.submit(cx),
            _ => {}
        });
        Self { store, sorter, input, narrow: false, _subscription: subscription }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.set_value("", window, cx));
        let _ = self.store.set_draft("");
        cx.notify();
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().trim().to_string();
        if !text.is_empty() {
            cx.emit(Submit(text));
        }
    }
}

impl Render for Composer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let blank = self.input.read(cx).value().trim().is_empty();
        let sort = Button::new("sort")
            .primary()
            .small()
            .label("Sort")
            .tooltip("Add to the journal and sort")
            .disabled(blank)
            .on_click(cx.listener(|this, _, _, cx| this.submit(cx)));
        let hint = if self.narrow { "sorts it" } else { "sorts it into tasks, events and notes" };
        let theme = cx.theme();
        v_flex()
            .w_full()
            .rounded(px(12.))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow_sm()
            .child(
                div()
                    .px(px(6.))
                    .pt(px(6.))
                    .child(Textarea::new(&self.input).appearance(false).text_size(px(16.)).line_height(px(24.))),
            )
            .child(
                h_flex()
                    .pl(px(18.))
                    .pr(px(10.))
                    .pb(px(10.))
                    .gap_2()
                    .text_size(px(12.))
                    .text_color(theme.muted_foreground)
                    .child(Icon::new(IconName::Sparkles).size(px(13.)))
                    .child(div().flex_1().min_w_0().truncate().child(format!("{} {hint}", self.sorter)))
                    .child(keys("↩"))
                    .child(sort),
            )
    }
}
