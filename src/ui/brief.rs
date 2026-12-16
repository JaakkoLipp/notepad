use chrono::NaiveDateTime;
use gpui_kit::assets::IconName;
use gpui_kit::base::Disableable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Workspace;
use super::style::{empty_state, icon_button};
use crate::agent;
use crate::store::STAMP;

const WRITING: &str = "Writing the brief";

impl Workspace {
    pub(super) fn brief_column(&self, cx: &mut Context<Self>) -> Div {
        let writing = self.busy.iter().any(|b| b == WRITING);
        let content = match &self.brief {
            Some(brief) => TextView::markdown("brief", brief.body.clone()).into_any_element(),
            None => empty_state(IconName::Newspaper, "No brief yet", "It arrives at 06:30.", cx)
                .child(
                    Button::new("write-brief")
                        .primary()
                        .small()
                        .mt_2()
                        .label(if writing { "Writing…" } else { "Write one now" })
                        .disabled(writing)
                        .on_click(cx.listener(|this, _, _, cx| this.write_brief(cx))),
                )
                .into_any_element(),
        };
        let refresh = self.brief.is_some().then(|| {
            icon_button("rewrite-brief", IconName::RefreshCw, "Write a fresh brief")
                .disabled(writing)
                .on_click(cx.listener(|this, _, _, cx| this.write_brief(cx)))
        });
        let date = self.brief.as_ref().and_then(|b| NaiveDateTime::parse_from_str(&b.created, STAMP).ok());
        let theme = cx.theme();
        v_flex()
            .w(px(380.))
            .flex_shrink_0()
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
                    .child(Icon::new(IconName::Newspaper).size_4().text_color(theme.link))
                    .child(div().flex_1().font_medium().child("Morning Brief"))
                    .children(date.map(|d| {
                        div().text_xs().text_color(theme.muted_foreground).child(d.format("%a %-d %b").to_string())
                    }))
                    .children(refresh),
            )
            .child(v_flex().flex_1().min_h_0().px_5().py_4().overflow_y_scrollbar().child(content))
    }

    fn write_brief(&mut self, cx: &mut Context<Self>) {
        let run = self.background(WRITING, agent::BRIEF_PROMPT, cx);
        cx.spawn(async move |this, cx| {
            let result = run.await;
            this.update(cx, |this, cx| this.finish(WRITING, &result, cx)).ok();
        })
        .detach();
    }
}
