use chrono::NaiveDateTime;
use gpui_kit::assets::IconName;
use gpui_kit::base::Disableable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Workspace;
use super::style::{PANEL, PANEL_MIN, TOGGLES, empty_state, icon_button, toolbar};
use crate::agent;
use crate::store::STAMP;

const WRITING: &str = "Writing the brief";

impl Workspace {
    pub(super) fn brief_column(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let writing = self.busy.iter().any(|b| b == WRITING);
        let content = match &self.brief {
            Some(brief) => TextView::markdown("brief", brief.body.clone()).into_any_element(),
            None => empty_state(IconName::Newspaper, "No Brief Yet", "It arrives at 06:30.", cx)
                .child(
                    Button::new("write-brief")
                        .primary()
                        .small()
                        .mt_2()
                        .label(if writing { "Writing…" } else { "Write One Now" })
                        .disabled(writing)
                        .on_click(cx.listener(|this, _, _, cx| this.write_brief(cx))),
                )
                .into_any_element(),
        };
        let refresh = self.brief.is_some().then(|| {
            icon_button("rewrite-brief", IconName::RefreshCw, "Write a Fresh Brief")
                .disabled(writing)
                .on_click(cx.listener(|this, _, _, cx| this.write_brief(cx)))
        });
        let date = self.brief.as_ref().and_then(|b| NaiveDateTime::parse_from_str(&b.created, STAMP).ok());
        let theme = cx.theme();
        v_flex()
            .id("brief-column")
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
                        .gap_2()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .line_height(px(18.))
                                        .font_semibold()
                                        .child("Morning Brief"),
                                )
                                .children(date.map(|d| {
                                    div()
                                        .text_size(px(11.))
                                        .line_height(px(14.))
                                        .text_color(theme.muted_foreground)
                                        .child(d.format("%A, %-d %B").to_string())
                                })),
                        )
                        .children(refresh),
                ),
            )
            .child(v_flex().flex_1().min_h_0().px(px(20.)).pt(px(4.)).pb(px(24.)).overflow_y_scrollbar().child(content))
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
