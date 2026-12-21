use chrono::{NaiveDate, NaiveDateTime};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::style::area_label;
use super::{Workspace, today};
use crate::store::{Entry, Item, Kind, STAMP};

impl Workspace {
    pub(super) fn journal_page(&self, cx: &mut Context<Self>) -> Div {
        let today = today();
        let mut days: Vec<(NaiveDate, Vec<AnyElement>)> = Vec::new();
        for entry in &self.entries {
            let at = NaiveDateTime::parse_from_str(&entry.item.created, STAMP).unwrap_or_default();
            if days.last().is_none_or(|(day, _)| *day != at.date()) {
                days.push((at.date(), Vec::new()));
            }
            let row = self.entry(entry, &at.format("%H:%M").to_string(), today, cx);
            days.last_mut().expect("pushed above").1.push(row);
        }
        let days = days.into_iter().map(|(date, entries)| {
            v_flex()
                .gap(px(18.))
                .child(div().text_size(px(13.)).font_semibold().child(day_name(date, today)))
                .children(entries)
        });
        let earlier = (self.entries.len() >= self.entries_shown).then(|| {
            Button::new("earlier")
                .ghost()
                .small()
                .label("Show Earlier")
                .on_click(cx.listener(|this, _, _, cx| this.show_earlier(cx)))
        });
        v_flex()
            .gap(px(28.))
            .child(self.composer.clone())
            .when(self.entries.is_empty(), |d| d.child(first_entry(cx)))
            .children(days)
            .children(earlier.map(|b| h_flex().justify_center().child(b)))
    }

    /// The words as they were written, and under them what they became.
    fn entry(&self, entry: &Entry, time: &str, today: NaiveDate, cx: &mut Context<Self>) -> AnyElement {
        let item = &entry.item;
        let words = item.entry.clone().unwrap_or_default();
        let repeats = entry.split.is_empty() && item.title.trim().eq_ignore_ascii_case(words.trim());
        let (kept, sorted) = (item.deleted.is_none(), item.kind != Kind::Inbox);
        let rows: Vec<_> = (kept && sorted)
            .then_some((item, !repeats))
            .into_iter()
            .chain(entry.split.iter().map(|item| (item, true)))
            .map(|(item, titled)| self.sorted_row(item, titled, today, cx))
            .collect();
        let theme = cx.theme();
        let tile = v_flex().p(px(4.)).rounded(px(8.)).bg(theme.muted).children(rows);
        let row = h_flex()
            .id(("entry", item.id as usize))
            .items_start()
            .gap(px(12.))
            .child(
                div()
                    .w(px(36.))
                    .flex_shrink_0()
                    .text_size(px(12.))
                    .line_height(px(23.))
                    .text_color(theme.muted_foreground)
                    .child(time.to_string()),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(8.))
                    .child(div().text_size(px(15.)).line_height(px(23.)).child(words))
                    .child(if kept && !sorted { tile.child(self.unsorted_row(item, cx)) } else { tile }),
            );
        let ids: Vec<i64> = kept.then_some(item.id).into_iter().chain(entry.split.iter().map(|i| i.id)).collect();
        let workspace = cx.entity().downgrade();
        row.context_menu(move |menu, _, _| {
            let (ids, workspace) = (ids.clone(), workspace.clone());
            menu.item(PopupMenuItem::new("Delete Entry").danger().on_click(move |_, window, cx| {
                workspace.update(cx, |this, cx| this.delete(ids.clone(), window, cx)).ok();
            }))
        })
        .into_any_element()
    }

    fn unsorted_row(&self, item: &Item, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = item.id;
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let (mark, state) = match self.sorting() {
            true => (Spinner::new().xsmall().color(muted).into_any_element(), "Sorting…"),
            false => (Icon::new(IconName::CircleDashed).size(px(14.)).into_any_element(), "Waiting to be sorted"),
        };
        h_flex()
            .id(("unsorted", id as usize))
            .h(px(30.))
            .px(px(8.))
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(muted)
            .hover(|d| d.bg(theme.secondary_hover))
            .when(self.selected == Some(id), |d| d.bg(theme.accent))
            .child(h_flex().w(px(16.)).flex_shrink_0().justify_center().child(mark))
            .child(state)
            .on_click(cx.listener(move |this, _, window, cx| this.open(id, window, cx)))
    }

    /// One thing an entry became. The title is left out when it only repeats the words above.
    fn sorted_row(&self, item: &Item, titled: bool, today: NaiveDate, cx: &mut Context<Self>) -> AnyElement {
        let id = item.id;
        let mark = self.mark(item, cx);
        let due = self.due(item, today, cx);
        let theme = cx.theme();
        let title = match (titled, item.title.trim()) {
            (false, _) => super::editor::kind_label(item.kind),
            (true, "") => "Untitled",
            (true, title) => title,
        };
        let quiet = item.done || !titled;
        h_flex()
            .id(("sorted", id as usize))
            .h(px(30.))
            .px(px(8.))
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .text_size(px(13.))
            .hover(|d| d.bg(theme.secondary_hover))
            .when(self.selected == Some(id), |d| d.bg(theme.accent))
            .child(h_flex().w(px(16.)).flex_shrink_0().justify_center().child(mark))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(quiet, |d| d.text_color(theme.muted_foreground))
                    .when(item.done, |d| d.line_through())
                    .child(title.to_string()),
            )
            .children(item.area.as_deref().filter(|_| self.editor.is_none()).map(|area| area_label(area, cx)))
            .children(due)
            .on_click(cx.listener(move |this, _, window, cx| this.open(id, window, cx)))
            .context_menu(self.item_menu(item, cx))
            .into_any_element()
    }
}

/// What a new journal shows in place of entries: how one turns out.
fn first_entry(cx: &App) -> Div {
    let theme = cx.theme();
    let row = |icon: IconName, title: &'static str, area: &'static str, due: &'static str| {
        h_flex()
            .h(px(30.))
            .px(px(8.))
            .gap(px(8.))
            .text_size(px(13.))
            .child(h_flex().w(px(16.)).justify_center().child(Icon::new(icon).size(px(15.))))
            .child(div().flex_1().child(title))
            .child(area_label(area, cx))
            .child(div().text_size(px(12.)).child(due))
    };
    v_flex()
        .gap(px(8.))
        .text_color(theme.muted_foreground)
        .child(div().text_size(px(13.)).font_semibold().child("For example"))
        .child(
            div()
                .text_size(px(15.))
                .line_height(px(23.))
                .child("dentist tue 9, ask about the crown. and an idea: a sourdough newsletter"),
        )
        .child(
            v_flex()
                .p(px(4.))
                .rounded(px(8.))
                .bg(theme.muted)
                .child(row(IconName::Calendar, "Dentist", "Health", "Tue 09:00"))
                .child(row(IconName::StickyNote, "Sourdough newsletter", "Ideas", "")),
        )
        .child(div().text_size(px(13.)).child("Your words stay as you wrote them. What they became goes underneath."))
}

fn day_name(date: NaiveDate, today: NaiveDate) -> String {
    match (today - date).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => date.format("%A").to_string(),
        _ if date.format("%Y").to_string() == today.format("%Y").to_string() => date.format("%A, %-d %B").to_string(),
        _ => date.format("%-d %B %Y").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::day_name;

    #[test]
    fn names_days() {
        let today = "2026-12-21".parse().unwrap();
        let name = |date: &str| day_name(date.parse().unwrap(), today);
        assert_eq!(name("2026-12-21"), "Today");
        assert_eq!(name("2026-12-20"), "Yesterday");
        assert_eq!(name("2026-12-15"), "Tuesday");
        assert_eq!(name("2026-12-14"), "Monday, 14 December");
        assert_eq!(name("2025-12-31"), "31 December 2025");
    }
}
