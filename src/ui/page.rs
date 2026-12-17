use chrono::{Local, NaiveDate, NaiveDateTime};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::sidebar::VIEWS;
use super::style::{area_tag, empty_state, heading, icon_button, keys};
use super::{Page, Workspace, today};
use crate::markdown::plain;
use crate::store::{Item, Kind, STAMP, View};

pub(super) fn page_title(page: &Page) -> (IconName, String) {
    match page {
        Page::Items(View::Area(area)) => (IconName::Hash, area.clone()),
        Page::Items(View::Deleted) => (IconName::Trash, "Recently deleted".into()),
        Page::Items(view) => VIEWS
            .iter()
            .find(|(_, _, v)| v == view)
            .map_or((IconName::Newspaper, "Brief".into()), |(label, icon, _)| (*icon, label.to_string())),
        Page::Jobs => (IconName::Clock, "Jobs".into()),
    }
}

impl Workspace {
    pub(super) fn page(&self, cx: &mut Context<Self>) -> AnyElement {
        let content = match &self.page {
            Page::Items(View::Notes) if !self.items.is_empty() => self.notes(cx),
            Page::Items(view) => self.rows(view, cx),
            Page::Jobs => self.jobs_page(cx).into_any_element(),
        };
        let column = v_flex()
            .w_full()
            .px_6()
            .pb_8()
            .gap_4()
            .map(|d| if self.editor.is_some() { d } else { d.max_w(px(760.)).mx_auto() })
            .child(self.header(cx))
            .when(!matches!(self.page, Page::Jobs | Page::Items(View::Deleted)), |d| d.child(self.capture_card(cx)))
            .child(content);
        div()
            .h_full()
            .map(|d| if self.editor.is_some() { d.w(px(320.)).flex_shrink_0() } else { d.flex_1().min_w_0() })
            .overflow_y_scrollbar()
            .child(column)
            .into_any_element()
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let (icon, title) = page_title(&self.page);
        let n = |view: &View| self.counts.get(view).copied().unwrap_or_default();
        let subtitle = match &self.page {
            Page::Items(View::Today) => Local::now().format("%A %-d %B").to_string(),
            Page::Items(View::Upcoming) => "Next two weeks".into(),
            Page::Items(View::Inbox) if n(&View::Inbox) == 0 => "All filed".into(),
            Page::Items(View::Inbox) => format!("{} waiting to be filed", n(&View::Inbox)),
            Page::Items(View::Notes) => plural(n(&View::Notes), "note", "notes"),
            Page::Items(View::Deleted) => "Removed for good after 30 days".into(),
            Page::Items(view) => format!("{} open", n(view)),
            Page::Jobs => plural(self.jobs.len(), "scheduled prompt", "scheduled prompts"),
        };
        let action = match &self.page {
            Page::Items(View::Notes | View::Area(_)) => Some(
                Button::new("new-note")
                    .primary()
                    .small()
                    .icon(Icon::new(IconName::SquarePen))
                    .when(self.editor.is_none(), |b| b.label("New note"))
                    .tooltip(format!("New note  {}", keys("Shift N")))
                    .on_click(cx.listener(|this, _, window, cx| this.new_note(window, cx))),
            ),
            Page::Items(View::Today) => Some(
                Button::new("todays-note")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::NotebookPen))
                    .label("Today's note")
                    .on_click(cx.listener(|this, _, window, cx| this.open_journal(window, cx))),
            ),
            _ => None,
        };
        let muted = cx.theme().muted_foreground;
        v_flex()
            .pt_8()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(icon).size_6().text_color(muted))
                    .child(div().flex_1().min_w_0().text_2xl().font_semibold().truncate().child(title))
                    .children(action),
            )
            .child(div().text_sm().text_color(muted).child(subtitle))
    }

    fn capture_card(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let hint = match self.saved {
            Some(_) => h_flex()
                .gap_1()
                .text_color(theme.success)
                .child(Icon::new(IconName::Check).size_3p5())
                .child("Saved to Inbox"),
            None => h_flex().text_color(theme.muted_foreground).child("↵"),
        };
        h_flex()
            .gap_3()
            .px_4()
            .h_12()
            .rounded(px(12.))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow_sm()
            .child(Icon::new(IconName::Plus).text_color(theme.muted_foreground))
            .child(div().flex_1().min_w_0().child(Input::new(&self.capture).appearance(false)))
            .child(hint.text_xs())
    }

    fn rows(&self, view: &View, cx: &mut Context<Self>) -> AnyElement {
        let today = today();
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut group = None;
        for (ix, item) in self.items.iter().enumerate() {
            let key = group_of(view, item, today);
            if key.is_some() && key != group {
                rows.push(heading(key.clone().unwrap_or_default(), cx).into_any_element());
                group = key;
            }
            rows.push(match view {
                View::Deleted => self.deleted_row(ix, item, cx).into_any_element(),
                _ => self.row(ix, item, view, today, cx).into_any_element(),
            });
        }
        if rows.is_empty() {
            let (icon, title, hint) = match view {
                View::Today => {
                    (IconName::Sun, "Nothing due today", format!("Enjoy the calm. {} captures anything.", keys("N")))
                }
                View::Upcoming => (
                    IconName::CalendarDays,
                    "Nothing in the next two weeks",
                    "Dated tasks and events show up here.".into(),
                ),
                View::Inbox => {
                    (IconName::Inbox, "Inbox zero", "New captures wait here until the AI files them.".into())
                }
                View::Notes => {
                    (IconName::StickyNote, "No notes yet", "Ideas and references you capture end up here.".into())
                }
                View::Tasks => {
                    (IconName::CircleCheck, "No open tasks", "Anything to do lands here, grouped by area.".into())
                }
                View::Deleted => {
                    (IconName::Trash, "Nothing deleted", "Deleted notes and tasks wait here for 30 days.".into())
                }
                View::Brief | View::Area(_) => (IconName::Hash, "Nothing open here", String::new()),
            };
            return empty_state(icon, title, &hint, cx).into_any_element();
        }
        v_flex().gap_px().children(rows).into_any_element()
    }

    fn deleted_row(&self, ix: usize, item: &Item, cx: &mut Context<Self>) -> Div {
        let id = item.id;
        let title = if item.title.trim().is_empty() { "Untitled".to_string() } else { item.title.clone() };
        let deleted = NaiveDateTime::parse_from_str(item.deleted.as_deref().unwrap_or_default(), STAMP)
            .map(|t| t.format("Deleted %-d %b, %H:%M").to_string())
            .unwrap_or_default();
        let restore = icon_button(("restore", ix), IconName::RotateCcw, "Restore").on_click(cx.listener(
            move |this, _, _, cx| {
                let restored = this.store.undelete(id);
                this.report(restored);
                this.reload(cx);
            },
        ));
        let purge = icon_button(("purge", ix), IconName::Trash, "Delete forever").on_click({
            let title = title.clone();
            cx.listener(move |this, _, window, cx| this.confirm_purge(id, &title, window, cx))
        });
        let icon = match item.kind {
            Kind::Task => IconName::CircleCheck,
            Kind::Event => IconName::Clock,
            Kind::Inbox => IconName::Inbox,
            Kind::Note | Kind::Brief => IconName::StickyNote,
        };
        let muted = cx.theme().muted_foreground;
        h_flex()
            .px_3()
            .py_2()
            .gap_3()
            .text_color(muted)
            .child(h_flex().w(px(18.)).flex_shrink_0().justify_center().child(Icon::new(icon).size_4()))
            .child(
                v_flex().flex_1().min_w_0().child(div().truncate().child(title)).child(div().text_xs().child(deleted)),
            )
            .child(restore)
            .child(purge)
    }

    fn confirm_purge(&mut self, id: i64, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (workspace, description) = (cx.entity().downgrade(), format!("‘{title}’ can't be restored."));
        window.open_alert_dialog(cx, move |alert, _, _| {
            let workspace = workspace.clone();
            alert
                .title("Delete forever?")
                .description(description.clone())
                .show_cancel(true)
                .ok_text("Delete forever")
                .ok_variant(ButtonVariant::Danger)
                .on_ok(move |_, _, cx| {
                    workspace
                        .update(cx, |this, cx| {
                            let purged = this.store.purge(id);
                            this.report(purged);
                            this.reload(cx);
                        })
                        .ok();
                    true
                })
        });
    }

    fn row(&self, ix: usize, item: &Item, view: &View, today: NaiveDate, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = item.id;
        let muted = cx.theme().muted_foreground;
        let mark = match item.kind {
            Kind::Task => self.check(ix, id, item.done, cx).into_any_element(),
            Kind::Event => Icon::new(IconName::Clock).size_4().text_color(muted).into_any_element(),
            Kind::Inbox if self.filing => Spinner::new().xsmall().color(muted).into_any_element(),
            Kind::Inbox => div().size_1p5().rounded_full().bg(cx.theme().primary).into_any_element(),
            Kind::Note | Kind::Brief => Icon::new(IconName::StickyNote).size_4().text_color(muted).into_any_element(),
        };
        let theme = cx.theme();
        let due = item.due.as_deref().and_then(|due| match view {
            View::Upcoming => due.split_once('T').map(|(_, time)| time.to_string()),
            _ => Some(when(due, today)),
        });
        let late = item.kind == Kind::Task && !item.done && item.due.as_deref() < Some(today.to_string().as_str());
        let preview = plain(item.body.lines().find(|l| !l.trim().is_empty()).unwrap_or_default());
        let show_area = self.editor.is_none() && matches!(view, View::Today | View::Upcoming);
        h_flex()
            .id(("item", ix))
            .px_3()
            .py_2()
            .gap_3()
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|d| d.bg(theme.muted))
            .when(self.selected == Some(id), |d| d.bg(theme.accent))
            .child(h_flex().w(px(18.)).flex_shrink_0().justify_center().child(mark))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().when(item.done, |d| d.line_through().text_color(muted)).map(|d| {
                        match item.title.trim().is_empty() {
                            true => d.text_color(muted).child("Untitled"),
                            false => d.child(item.title.clone()),
                        }
                    }))
                    .when(!preview.is_empty(), |d| {
                        d.child(div().text_xs().text_color(muted).truncate().child(preview))
                    }),
            )
            .children(item.area.as_deref().filter(|_| show_area).map(|area| area_tag(area, cx)))
            .children(due.map(|due| {
                h_flex()
                    .gap_1()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(if late { theme.link } else { muted })
                    .child(Icon::new(IconName::Calendar).size_3())
                    .child(due)
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.open(id, window, cx)))
    }

    fn check(&self, ix: usize, id: i64, done: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let accent = theme.primary;
        div()
            .id(("done", ix))
            .size(px(18.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(if done { accent } else { theme.muted_foreground })
            .when(done, |d| {
                d.bg(accent).child(Icon::new(IconName::Check).size_3().text_color(theme.primary_foreground))
            })
            .hover(|d| d.border_color(accent))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.set_done(id, !done, cx);
            }))
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn group_of(view: &View, item: &Item, today: NaiveDate) -> Option<String> {
    match view {
        View::Tasks => Some(item.area.clone().unwrap_or_else(|| "No area".into())),
        View::Upcoming => item.due.as_deref().map(|due| day(&due[..10], today, "%A %-d %B")),
        _ => None,
    }
}

fn day(date: &str, today: NaiveDate, format: &str) -> String {
    match date.parse::<NaiveDate>() {
        Ok(d) if d == today => "Today".into(),
        Ok(d) if Some(d) == today.succ_opt() => "Tomorrow".into(),
        Ok(d) => d.format(format).to_string(),
        Err(_) => date.into(),
    }
}

fn when(due: &str, today: NaiveDate) -> String {
    match due.split_once('T') {
        Some((date, time)) => format!("{} {time}", day(date, today, "%a %-d %b")),
        None => day(due, today, "%a %-d %b"),
    }
}
