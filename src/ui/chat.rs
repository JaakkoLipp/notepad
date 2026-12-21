use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::Disableable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::style::{PANEL, PANEL_MIN, TOGGLES, icon_button, toolbar};
use crate::agent::{self, Event};
use crate::config::Config;

const SUGGESTIONS: [&str; 4] =
    ["What's on today?", "Plan my week", "What's still open from last week?", "What was on my mind this week?"];

enum Entry {
    User(String),
    Assistant(String),
    Tools(Vec<String>),
    Error(String),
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
        let placeholder = format!("Message {}…", cfg.cli.name());
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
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
        if !text.is_empty() && self.running.is_none() {
            self.input.update(cx, |input, cx| input.set_value("", window, cx));
            self.ask(text.clone(), &text, cx);
        }
    }

    /// Sends `prompt` to the agent, showing `text` as the message.
    pub(super) fn ask(&mut self, text: String, prompt: &str, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        let prompt = match self.session {
            None => agent::header(&self.cfg) + prompt,
            Some(_) => prompt.to_string(),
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
        match (event, self.entries.last_mut()) {
            (Event::Session(id), _) => self.session = Some(id),
            (Event::Text(text), Some(Entry::Assistant(reply))) => reply.push_str(&text),
            (Event::Text(text), _) => self.entries.push(Entry::Assistant(text)),
            (Event::Tool(name), Some(Entry::Tools(tools))) if tools.contains(&name) => {}
            (Event::Tool(name), Some(Entry::Tools(tools))) => tools.push(name),
            (Event::Tool(name), _) => self.entries.push(Entry::Tools(vec![name])),
            (Event::Done(Err(e)), _) => self.entries.push(Entry::Error(e)),
            (Event::Done(Ok(())), _) => {}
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

    /// Your messages are bubbles on the right; the replies are plain text.
    fn message(&self, ix: usize, cx: &App) -> Div {
        let theme = cx.theme();
        let note = |icon: IconName, color: Hsla| {
            h_flex()
                .items_start()
                .gap(px(6.))
                .text_size(px(12.))
                .text_color(color)
                .child(Icon::new(icon).size(px(12.)).mt(px(3.)).flex_shrink_0())
        };
        match &self.entries[ix] {
            Entry::User(text) => h_flex().justify_end().child(
                div()
                    .max_w(relative(0.85))
                    .px(px(12.))
                    .py(px(7.))
                    .rounded(px(14.))
                    .bg(theme.accent)
                    .child(text.clone()),
            ),
            Entry::Assistant(text) => div().child(TextView::markdown(("reply", ix), text.clone())),
            Entry::Tools(tools) => note(IconName::Wrench, theme.muted_foreground)
                .child(div().flex_1().min_w_0().child(format!("Used {}", tools.join(", ")))),
            Entry::Error(e) => note(IconName::CircleAlert, theme.link).child(div().flex_1().min_w_0().child(e.clone())),
        }
    }

    fn empty(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let chips = SUGGESTIONS.iter().enumerate().map(|(ix, text)| {
            div()
                .id(("suggestion", ix))
                .px(px(12.))
                .py(px(7.))
                .rounded(px(8.))
                .bg(theme.muted)
                .text_size(px(13.))
                .cursor_pointer()
                .hover(|d| d.bg(theme.secondary_hover))
                .child(*text)
                .on_click(cx.listener(move |this, _, _, cx| this.ask(text.to_string(), text, cx)))
        });
        v_flex()
            .flex_1()
            .justify_center()
            .px_6()
            .gap_3()
            .child(h_flex().justify_center().child(Icon::new(IconName::Sparkles).size(px(28.)).text_color(theme.link)))
            .child(
                div()
                    .text_center()
                    .text_size(px(15.))
                    .font_semibold()
                    .child(format!("Ask {} About Your Notes", self.cfg.cli.name())),
            )
            .child(
                div()
                    .text_center()
                    .text_size(px(13.))
                    .text_color(theme.muted_foreground)
                    .child("It can read and sort your notebook, search the web and use your Google apps."),
            )
            .child(v_flex().pt_2().gap_2().children(chips))
    }
}

fn thinking(name: &str, muted: Hsla) -> Div {
    let dots = (0..3usize).map(move |i| {
        div().size_1p5().rounded_full().bg(muted).with_animation(
            ("dot", i),
            Animation::new(Duration::from_millis(1200)).repeat(),
            move |dot, t| dot.opacity(0.25 + 0.75 * (1.0 - ((t + i as f32 / 3.0) % 1.0 * 2.0 - 1.0).abs())),
        )
    });
    h_flex()
        .gap_2()
        .text_size(px(12.))
        .text_color(muted)
        .child(h_flex().gap_1().children(dots))
        .child(format!("{name} is thinking…"))
}

impl Render for Chat {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let messages: Vec<_> = (0..self.entries.len()).map(|ix| self.message(ix, cx)).collect();
        let empty = self.entries.is_empty().then(|| self.empty(cx));
        let send = Button::new("send")
            .primary()
            .small()
            .icon(Icon::new(IconName::ArrowUp))
            .disabled(self.running.is_some())
            .on_click(cx.listener(|this, _, window, cx| this.send(window, cx)));
        let new_chat = icon_button("new-chat", IconName::MessageCirclePlus, "New Chat")
            .on_click(cx.listener(|this, _, _, cx| this.reset(cx)));
        let theme = cx.theme();
        let name = self.cfg.cli.name();
        v_flex()
            .w(PANEL)
            .min_w(PANEL_MIN)
            .h_full()
            .border_l_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(
                toolbar(false, window).child(
                    h_flex()
                        .w_full()
                        .pl(px(8.))
                        .pr(TOGGLES)
                        .child(div().flex_1().text_size(px(14.)).font_semibold().child(name))
                        .child(new_chat),
                ),
            )
            .children(empty)
            .when(!self.entries.is_empty(), |d| {
                d.child(
                    v_flex()
                        .id("messages")
                        .flex_1()
                        .min_h_0()
                        .px(px(20.))
                        .pt(px(4.))
                        .pb(px(16.))
                        .gap(px(12.))
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .children(messages)
                        .when(self.running.is_some(), |d| d.child(thinking(name, theme.muted_foreground))),
                )
            })
            .child(
                h_flex()
                    .m(px(12.))
                    .h(px(38.))
                    .pl(px(6.))
                    .pr(px(5.))
                    .gap_2()
                    .rounded(px(10.))
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .child(div().flex_1().child(Input::new(&self.input).appearance(false)))
                    .child(send),
            )
    }
}
