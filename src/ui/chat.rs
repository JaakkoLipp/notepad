use std::time::Duration;

use chrono::{DateTime, Local};
use gpui_kit::assets::IconName;
use gpui_kit::base::Disableable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::style::icon_button;
use crate::agent::{self, Event};
use crate::config::Config;

const SUGGESTIONS: [&str; 4] =
    ["What's on today?", "Plan my week", "Tidy up my inbox", "What did I capture this week?"];
const INDENT: Pixels = px(40.);

enum Entry {
    User { text: String, at: DateTime<Local> },
    Assistant { text: String, at: DateTime<Local> },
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
        self.entries.push(Entry::User { text, at: Local::now() });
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
            (Event::Text(text), Some(Entry::Assistant { text: reply, .. })) => reply.push_str(&text),
            (Event::Text(text), _) => self.entries.push(Entry::Assistant { text, at: Local::now() }),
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

    fn message(&self, ix: usize, header: bool, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let (from_user, text, at) = match &self.entries[ix] {
            Entry::User { text, at } => (true, text, at),
            Entry::Assistant { text, at } => (false, text, at),
            Entry::Tools(tools) => {
                return h_flex()
                    .pl(INDENT)
                    .gap_1p5()
                    .text_xs()
                    .text_color(muted)
                    .child(Icon::new(IconName::Wrench).size_3())
                    .child(format!("Used {}", tools.join(", ")));
            }
            Entry::Error(e) => {
                return h_flex()
                    .pl(INDENT)
                    .gap_1p5()
                    .items_start()
                    .text_xs()
                    .text_color(theme.link)
                    .child(Icon::new(IconName::CircleAlert).size_3().mt_0p5())
                    .child(div().flex_1().child(e.clone()));
            }
        };
        let body = match from_user {
            true => div().child(text.clone()).into_any_element(),
            false => TextView::markdown(("reply", ix), text.clone()).into_any_element(),
        };
        if !header {
            return div().pl(INDENT).child(body);
        }
        let avatar = div().size(px(28.)).flex_shrink_0().rounded_full().flex().items_center().justify_center();
        let avatar = match from_user {
            true => avatar.bg(theme.accent).text_xs().font_semibold().child("Y"),
            false => avatar
                .bg(theme.primary)
                .child(Icon::new(IconName::Sparkles).size_3p5().text_color(theme.primary_foreground)),
        };
        let name = if from_user { "You" } else { self.cfg.cli.name() };
        h_flex().items_start().gap_3().child(avatar).child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().text_sm().font_semibold().child(name))
                        .child(div().text_xs().text_color(muted).child(at.format("%H:%M").to_string())),
                )
                .child(body),
        )
    }

    fn empty(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let chips = SUGGESTIONS.iter().enumerate().map(|(ix, text)| {
            div()
                .id(("suggestion", ix))
                .px_3()
                .py_2()
                .rounded(px(8.))
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .text_sm()
                .cursor_pointer()
                .hover(|d| d.border_color(theme.muted_foreground))
                .child(*text)
                .on_click(cx.listener(move |this, _, _, cx| this.ask(text.to_string(), text, cx)))
        });
        v_flex()
            .flex_1()
            .justify_center()
            .px_6()
            .gap_3()
            .child(
                h_flex()
                    .size(px(44.))
                    .mx_auto()
                    .justify_center()
                    .rounded_full()
                    .bg(theme.accent)
                    .child(Icon::new(IconName::Sparkles).size_5().text_color(theme.link)),
            )
            .child(div().mx_auto().font_medium().child(format!("Ask {} about your notes", self.cfg.cli.name())))
            .child(
                div()
                    .text_center()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("It can read and file your notebook, search the web and use your Google apps."),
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
        .pl(INDENT)
        .gap_2()
        .text_xs()
        .text_color(muted)
        .child(h_flex().gap_1().children(dots))
        .child(format!("{name} is thinking…"))
}

impl Render for Chat {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut speaker = None;
        let mut messages = Vec::new();
        for (ix, entry) in self.entries.iter().enumerate() {
            let from_user = match entry {
                Entry::User { .. } => Some(true),
                Entry::Assistant { .. } => Some(false),
                _ => None,
            };
            let header = from_user.is_some() && from_user != speaker;
            speaker = from_user.or(speaker);
            messages.push(self.message(ix, header, cx));
        }
        let empty = self.entries.is_empty().then(|| self.empty(cx));
        let send = Button::new("send")
            .primary()
            .small()
            .icon(Icon::new(IconName::ArrowUp))
            .disabled(self.running.is_some())
            .on_click(cx.listener(|this, _, window, cx| this.send(window, cx)));
        let new_chat = icon_button("new-chat", IconName::SquarePen, "New chat")
            .on_click(cx.listener(|this, _, _, cx| this.reset(cx)));
        let theme = cx.theme();
        let name = self.cfg.cli.name();
        v_flex()
            .w(px(360.))
            .min_w(px(280.))
            .h_full()
            .border_l_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .child(
                h_flex()
                    .h_10()
                    .px_4()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(Icon::new(IconName::Sparkles).size_4().text_color(theme.link))
                    .child(div().flex_1().font_medium().child(name))
                    .child(new_chat),
            )
            .children(empty)
            .when(!self.entries.is_empty(), |d| {
                d.child(
                    v_flex()
                        .id("messages")
                        .flex_1()
                        .min_h_0()
                        .p_4()
                        .gap_3()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .children(messages)
                        .when(self.running.is_some(), |d| d.child(thinking(name, theme.muted_foreground))),
                )
            })
            .child(
                h_flex()
                    .m_3()
                    .h_10()
                    .pl_4()
                    .pr_1()
                    .gap_2()
                    .rounded(px(20.))
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border)
                    .child(div().flex_1().child(Input::new(&self.input).appearance(false)))
                    .child(send),
            )
    }
}
