use chrono::{NaiveDate, NaiveDateTime};
use gpui_kit::assets::IconName;
use gpui_kit::base::Selectable;
use gpui_kit::component::button::{Button, ButtonGroup};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::style::{empty_state, heading};
use super::{Page, Workspace, today};
use crate::markdown::{checklist, plain};
use crate::store::{Item, STAMP, View};

impl Workspace {
    /// The items in the order the page draws them: on Notes, filtered, pinned first, then grouped.
    pub(super) fn visible_items(&self, cx: &App) -> Vec<&Item> {
        let mut items: Vec<&Item> = self.items.iter().collect();
        if self.page == Page::Items(View::Notes) {
            let filter = self.notes_filter.read(cx).value().to_lowercase();
            items.retain(|i| i.title.to_lowercase().contains(&filter) || i.body.to_lowercase().contains(&filter));
            if self.by_recent {
                items.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| b.updated.cmp(&a.updated)));
            }
        }
        items
    }

    pub(super) fn notes(&self, cx: &mut Context<Self>) -> AnyElement {
        let today = today();
        let mut groups: Vec<(String, Vec<Stateful<Div>>)> = Vec::new();
        for (ix, item) in self.visible_items(cx).into_iter().enumerate() {
            let group = match item.area.clone() {
                _ if item.pinned => "Pinned".into(),
                _ if self.by_recent => recent_group(&item.updated, today),
                area => area.unwrap_or_else(|| "No area".into()),
            };
            if groups.last().is_none_or(|(last, _)| *last != group) {
                groups.push((group, Vec::new()));
            }
            let card = self.card(ix, item, cx);
            groups.last_mut().expect("pushed above").1.push(card);
        }
        let empty = groups.is_empty();
        let groups = groups.into_iter().map(|(group, cards)| {
            v_flex().child(heading(group, cx).px_0()).child(h_flex().flex_wrap().gap_3().children(cards))
        });
        let grouping = ButtonGroup::new("grouping")
            .outline()
            .small()
            .child(Button::new("areas").label("Areas").selected(!self.by_recent))
            .child(Button::new("recent").label("Recent").selected(self.by_recent))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                this.by_recent = clicked.contains(&1);
                cx.notify();
            }));
        let filter = Input::new(&self.notes_filter)
            .small()
            .cleanable(true)
            .prefix(Icon::new(IconName::ListFilter).text_color(cx.theme().muted_foreground));
        v_flex()
            .gap_2()
            .child(h_flex().gap_2().child(div().flex_1().min_w_0().child(filter)).child(grouping))
            .map(|d| match empty {
                true => d.child(empty_state(
                    IconName::ListFilter,
                    "No notes match",
                    "Try another word, or clear the filter.",
                    cx,
                )),
                false => d.children(groups),
            })
            .into_any_element()
    }

    fn card(&self, ix: usize, item: &Item, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let (id, muted) = (item.id, theme.muted_foreground);
        let edited = NaiveDateTime::parse_from_str(&item.updated, STAMP)
            .map_or_else(|_| item.updated.clone(), |t| t.format("%-d %b").to_string());
        let title = match item.title.trim().is_empty() {
            true => div().text_color(muted).child("Untitled"),
            false => div().child(item.title.clone()),
        };
        let (done, all) = checklist(&item.body);
        v_flex()
            .id(("card", ix))
            .w(px(220.))
            .h(px(172.))
            .p_3()
            .gap_2()
            .rounded(px(12.))
            .bg(theme.popover)
            .border_1()
            .border_color(if self.selected == Some(id) { theme.primary } else { theme.border })
            .cursor_pointer()
            .hover(|d| d.border_color(muted))
            .child(
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(title.flex_1().min_w_0().font_semibold().line_clamp(2))
                    .when(item.pinned, |d| d.child(Icon::new(IconName::Pin).size_3p5().mt_1().text_color(muted))),
            )
            .child(div().flex_1().min_h_0().text_sm().text_color(muted).line_clamp(6).child(plain(&item.body)))
            .child(h_flex().justify_between().text_xs().text_color(muted).child(edited).when(all > 0, |d| {
                d.child(h_flex().gap_1().child(Icon::new(IconName::ListChecks).size_3()).child(format!("{done}/{all}")))
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.open(id, window, cx)))
    }
}

pub(super) fn recent_group(updated: &str, today: NaiveDate) -> String {
    let Ok(date) = NaiveDateTime::parse_from_str(updated, STAMP).map(|t| t.date()) else {
        return updated.into();
    };
    match (today - date).num_days() {
        ..=0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=7 => "Previous 7 days".into(),
        8..=30 => "Previous 30 days".into(),
        _ => date.format("%B %Y").to_string(),
    }
}
