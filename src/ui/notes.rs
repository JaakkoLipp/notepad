use chrono::{NaiveDate, NaiveDateTime};
use gpui_kit::assets::IconName;
use gpui_kit::base::Selectable;
use gpui_kit::component::button::{Button, ButtonGroup};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::ContextMenuExt;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::style::{PANEL, SIDEBAR, empty_state, heading};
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

    pub(super) fn notes(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let today = today();
        let list = self.editor.is_some();
        let taken = |open: bool, width: Pixels| if open { width } else { px(0.) };
        let room =
            window.viewport_size().width - taken(self.show_sidebar, SIDEBAR) - taken(self.panel.is_some(), PANEL);
        let columns = if room < px(620.) { 2 } else { 3 };
        let mut groups: Vec<(String, Vec<AnyElement>)> = Vec::new();
        for item in self.visible_items(cx) {
            let group = match item.area.clone() {
                _ if item.pinned => "Pinned".into(),
                _ if self.by_recent => recent_group(&item.updated, today),
                area => area.unwrap_or_else(|| "No Area".into()),
            };
            if groups.last().is_none_or(|(last, _)| *last != group) {
                groups.push((group, Vec::new()));
            }
            let card = match list {
                true => self.note_row(item, cx).into_any_element(),
                false => self.card(item, cx).into_any_element(),
            };
            groups.last_mut().expect("pushed above").1.push(card);
        }
        let empty = groups.is_empty();
        let groups = groups.into_iter().map(|(group, cards)| {
            v_flex().child(heading(group, cx).when(!list, |d| d.px_0().pb(px(8.)))).map(|d| match list {
                true => d.children(cards),
                false => d.child(div().grid().grid_cols(columns).gap(px(12.)).children(cards)),
            })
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

    fn card(&self, item: &Item, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (id, muted) = (item.id, theme.muted_foreground);
        let (done, all) = checklist(&item.body);
        v_flex()
            .id(("card", id as usize))
            .h(px(164.))
            .p(px(12.))
            .gap(px(6.))
            .rounded(px(10.))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .cursor_pointer()
            .hover(|d| d.border_color(muted.opacity(0.6)))
            .child(
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(note_title(item, cx).flex_1().min_w_0().line_clamp(2))
                    .when(item.pinned, |d| {
                        d.child(Icon::new(IconName::Pin).size(px(13.)).mt(px(3.)).text_color(muted))
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(muted)
                    .line_clamp(5)
                    .child(plain(&item.body)),
            )
            .child(h_flex().justify_between().text_size(px(11.)).text_color(muted).child(edited(item)).when(
                all > 0,
                |d| {
                    d.child(
                        h_flex()
                            .gap_1()
                            .child(Icon::new(IconName::ListChecks).size(px(12.)))
                            .child(format!("{done}/{all}")),
                    )
                },
            ))
            .on_click(cx.listener(move |this, _, window, cx| this.open(id, window, cx)))
            .context_menu(self.item_menu(item, cx))
    }

    /// A note as a line in the list beside an open one.
    fn note_row(&self, item: &Item, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (id, muted) = (item.id, theme.muted_foreground);
        let preview = plain(item.body.lines().find(|l| !l.trim().is_empty()).unwrap_or_default());
        v_flex()
            .id(("note", id as usize))
            .px(px(10.))
            .py(px(7.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|d| d.bg(theme.muted))
            .when(self.selected == Some(id), |d| d.bg(theme.accent))
            .child(
                h_flex()
                    .gap_2()
                    .child(note_title(item, cx).flex_1().min_w_0().truncate())
                    .when(item.pinned, |d| d.child(Icon::new(IconName::Pin).size(px(12.)).text_color(muted))),
            )
            .child(
                h_flex()
                    .gap_2()
                    .text_size(px(12.))
                    .child(div().flex_shrink_0().child(edited(item)))
                    .child(div().flex_1().min_w_0().truncate().text_color(muted).child(preview)),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.open(id, window, cx)))
            .context_menu(self.item_menu(item, cx))
    }
}

fn note_title(item: &Item, cx: &App) -> Div {
    let title = div().text_size(px(13.)).line_height(px(18.)).font_semibold();
    match item.title.trim().is_empty() {
        true => title.text_color(cx.theme().muted_foreground).child("Untitled"),
        false => title.child(item.title.clone()),
    }
}

fn edited(item: &Item) -> String {
    NaiveDateTime::parse_from_str(&item.updated, STAMP)
        .map_or_else(|_| item.updated.clone(), |t| t.format("%-d %b").to_string())
}

pub(super) fn recent_group(updated: &str, today: NaiveDate) -> String {
    let Ok(date) = NaiveDateTime::parse_from_str(updated, STAMP).map(|t| t.date()) else {
        return updated.into();
    };
    match (today - date).num_days() {
        ..=0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=7 => "Previous 7 Days".into(),
        8..=30 => "Previous 30 Days".into(),
        _ => date.format("%B %Y").to_string(),
    }
}
