use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::agent::{self, Event};
use crate::config::Config;

enum Entry {
    User(String),
    Assistant(String),
    Note(String),
}

pub struct Chat {
    cfg: Config,
    entries: Vec<Entry>,
    session: Option<String>,
    input: Entity<InputState>,
    scroll: ScrollHandle,
    running: Option<Task<()>>,
    _subscription: Subscription,
}

impl Chat {
    pub fn new(cfg: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Ask, plan, or have it do something…"));
        let subscription = cx.subscribe_in(&input, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.send(window, cx);
            }
        });
        Self {
            cfg,
            entries: Vec::new(),
            session: None,
            input,
            scroll: ScrollHandle::new(),
            running: None,
            _subscription: subscription,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().trim().to_string();
        if text.is_empty() || self.running.is_some() {
            return;
        }
        self.input.update(cx, |input, cx| input.set_value("", window, cx));
        let prompt = match self.session {
            None => agent::header(&self.cfg) + &text,
            Some(_) => text.clone(),
        };
        self.entries.push(Entry::User(text));
        let events = agent::start(&self.cfg, &prompt, self.session.as_deref());
        self.running = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this.update(cx, |this, cx| this.apply(event, cx)).is_err() {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                this.running = None;
                cx.notify();
            })
            .ok();
        }));
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn apply(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Session(id) => self.session = Some(id),
            Event::Text(text) => match self.entries.last_mut() {
                Some(Entry::Assistant(reply)) => reply.push_str(&text),
                _ => self.entries.push(Entry::Assistant(text)),
            },
            Event::Tool(name) => self.entries.push(Entry::Note(name)),
            Event::Done(Err(e)) => self.entries.push(Entry::Note(e)),
            Event::Done(Ok(())) => {}
        }
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.entries.clear();
        self.session = None;
        self.running = None;
        cx.notify();
    }
}

impl Render for Chat {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let entries = self.entries.iter().enumerate().map(|(ix, entry)| match entry {
            Entry::User(text) => div()
                .self_end()
                .max_w(px(300.))
                .px_3()
                .py_2()
                .rounded(px(8.))
                .bg(theme.accent)
                .child(text.clone())
                .into_any_element(),
            Entry::Assistant(text) => TextView::markdown(("reply", ix), text.clone()).into_any_element(),
            Entry::Note(text) => div().text_xs().text_color(theme.muted_foreground).child(text.clone()).into_any_element(),
        });
        v_flex()
            .w(px(380.))
            .h_full()
            .border_l_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .child(
                h_flex()
                    .px_4()
                    .py_2()
                    .justify_between()
                    .text_color(theme.muted_foreground)
                    .child("Agent")
                    .child(Button::new("new-chat").ghost().label("New").on_click(cx.listener(|this, _, _, cx| this.reset(cx)))),
            )
            .child(
                v_flex()
                    .id("messages")
                    .flex_1()
                    .min_h_0()
                    .px_4()
                    .gap_3()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(entries)
                    .when(self.running.is_some(), |d| d.child(div().text_color(theme.muted_foreground).child("…"))),
            )
            .child(div().p_3().child(Input::new(&self.input)))
    }
}
