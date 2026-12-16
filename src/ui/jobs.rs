use chrono::NaiveDateTime;
use gpui_kit::assets::IconName;
use gpui_kit::base::Disableable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Workspace;
use super::style::{empty_state, icon_button};
use crate::jobs;
use crate::store::{Job, STAMP};

impl Workspace {
    pub(super) fn jobs_page(&self, cx: &mut Context<Self>) -> Div {
        if self.jobs.is_empty() {
            let hint = "Ask the agent: \"every Sunday at 18:00, review my week\"";
            return empty_state(IconName::Clock, "No scheduled jobs", hint, cx);
        }
        let cards: Vec<_> = self.jobs.iter().enumerate().map(|(ix, job)| self.job_card(ix, job, cx)).collect();
        v_flex().gap_3().children(cards)
    }

    fn job_card(&self, ix: usize, job: &Job, cx: &mut Context<Self>) -> Div {
        let running = self.running_jobs.contains(&job.id);
        let to_run = job.clone();
        let run = Button::new(("run", ix))
            .ghost()
            .small()
            .icon(Icon::new(IconName::Play))
            .label(if running { "Running…" } else { "Run now" })
            .disabled(running)
            .on_click(cx.listener(move |this, _, _, cx| this.run_job(to_run.clone(), cx)));
        let (id, workspace) = (job.id, cx.entity().downgrade());
        let more = icon_button(("job-more", ix), IconName::Ellipsis, "More").dropdown_menu(move |menu, _, _| {
            let workspace = workspace.clone();
            menu.item(PopupMenuItem::new("Remove").icon(Icon::new(IconName::Trash)).danger().on_click(
                move |_, _, cx| {
                    workspace.update(cx, |this, cx| this.remove_job(id, cx)).ok();
                },
            ))
        });
        let theme = cx.theme();
        let ran = job.last_run.as_deref().and_then(|at| NaiveDateTime::parse_from_str(at, STAMP).ok());
        let (dot, status) = match (job.last_status.as_deref(), ran) {
            (Some("ok"), Some(at)) => (theme.success, at.format("Ran %-d %b, %H:%M").to_string()),
            (Some(error), _) => (theme.primary, error.to_string()),
            _ => (theme.muted_foreground, "Not run yet".to_string()),
        };
        h_flex()
            .items_start()
            .gap_3()
            .p_4()
            .rounded(px(12.))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .size_8()
                    .flex_shrink_0()
                    .justify_center()
                    .rounded(px(8.))
                    .bg(theme.accent)
                    .child(Icon::new(IconName::Clock).size_4().text_color(theme.link)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(div().font_medium().truncate().child(job.name.clone()))
                    .child(div().text_sm().text_color(theme.muted_foreground).child(jobs::describe(&job.schedule)))
                    .child(div().text_xs().text_color(theme.muted_foreground).line_clamp(2).child(job.prompt.clone()))
                    .child(
                        h_flex()
                            .pt_1()
                            .gap_1p5()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(div().size_1p5().flex_shrink_0().rounded_full().bg(dot))
                            .child(div().line_clamp(2).child(status)),
                    ),
            )
            .child(h_flex().gap_1().child(run).child(more))
    }
}
