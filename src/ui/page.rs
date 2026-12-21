use chrono::{Local, NaiveDate, NaiveDateTime};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::sidebar::PAGES;
use super::style::{LIST, TOGGLES, area_label, empty_state, heading, icon_button, keys, toolbar};
use super::{NewEntry, Page, Workspace, today};
use crate::markdown::plain;
use crate::store::{Item, Kind, STAMP, View};

pub(super) fn page_title(page: &Page) -> (IconName, String) {
    match page {
        Page::Items(View::Area(area)) => (IconName::Folder, area.clone()),
        Page::Items(View::Deleted) => (IconName::Trash, "Recently Deleted".into()),
        Page::Jobs => (IconName::Clock, "Jobs".into()),
        _ => PAGES
            .iter()
            .find(|(_, _, p)| p == page)
            .map_or((IconName::Newspaper, "Brief".into()), |(label, icon, _)| (*icon, label.to_string())),
    }
}

impl Workspace {
    /// The page's column: its toolbar, and the content centred under it, or a narrow list when an item is open.
    pub(super) fn page(&self, first: bool, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let narrow = self.editor.is_some();
        let content = match &self.page {
            Page::Journal => self.journal_page(cx).into_any_element(),
            Page::Items(View::Notes) if !self.items.is_empty() => self.notes(window, cx),
            Page::Items(view) => self.rows(view, cx),
            Page::Jobs => self.jobs_page(cx).into_any_element(),
        };
        let column = v_flex()
            .w_full()
            .pb(px(40.))
            .map(|d| match narrow {
                true => d.px(px(14.)).pt(px(4.)),
                false => d.px(px(28.)).max_w(px(736.)).mx_auto().gap(px(18.)).child(self.header(cx)),
            })
            .child(content);
        v_flex()
            .id("page")
            .h_full()
            .bg(cx.theme().background)
            .map(|d| if narrow { d.w(LIST).flex_shrink_0() } else { d.flex_1().min_w_0() })
            .child(self.page_toolbar(first, narrow, window, cx))
            .child(div().flex_1().min_h_0().overflow_y_scrollbar().child(column))
    }

    fn page_toolbar(&self, first: bool, narrow: bool, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar = (!self.show_sidebar).then(|| {
            icon_button("show-sidebar", IconName::PanelLeft, &format!("Show Sidebar  {}", keys("\\")))
                .on_click(cx.listener(|this, _, window, cx| this.toggle_sidebar(window, cx)))
        });
        let title = narrow.then(|| {
            let (_, title) = page_title(&self.page);
            v_flex()
                .flex_1()
                .min_w_0()
                .pl(px(if self.show_sidebar { 10. } else { 4. }))
                .child(div().text_size(px(14.)).line_height(px(18.)).font_semibold().truncate().child(title))
                .child(
                    div()
                        .text_size(px(11.))
                        .line_height(px(14.))
                        .truncate()
                        .text_color(cx.theme().muted_foreground)
                        .child(self.subtitle()),
                )
        });
        let entry = (self.page != Page::Journal).then(|| {
            icon_button("new-entry", IconName::Plus, &format!("New Entry  {}", keys("N")))
                .on_click(|_, window, cx| window.dispatch_action(Box::new(NewEntry), cx))
        });
        let note = matches!(self.page, Page::Items(View::Notes | View::Area(_))).then(|| {
            icon_button("new-note", IconName::SquarePen, &format!("New Note  {}", keys("Shift N")))
                .on_click(cx.listener(|this, _, window, cx| this.new_note(window, cx)))
        });
        let last = !narrow && self.panel.is_none();
        toolbar(first, window).child(
            h_flex()
                .w_full()
                .gap_1()
                .when(last, |d| d.pr(TOGGLES))
                .children(sidebar)
                .map(|d| match title {
                    Some(title) => d.child(title),
                    None => d.child(div().flex_1()),
                })
                .children(entry)
                .children(note),
        )
    }

    fn subtitle(&self) -> String {
        let n = |view: &View| self.count(view);
        match &self.page {
            Page::Journal if self.sorting() && n(&View::Inbox) > 0 => "Sorting…".into(),
            Page::Journal if n(&View::Inbox) > 0 => format!("{} waiting to be sorted", n(&View::Inbox)),
            Page::Journal if self.entries.is_empty() => "Thoughts, tasks and plans, in any order".into(),
            Page::Journal => "Everything is sorted".into(),
            Page::Items(View::Today) => Local::now().format("%A, %-d %B").to_string(),
            Page::Items(View::Upcoming) => "Next two weeks".into(),
            Page::Items(View::Notes) => plural(n(&View::Notes), "note", "notes"),
            Page::Items(View::Deleted) => "Removed for good after 30 days".into(),
            Page::Items(view) => format!("{} open", n(view)),
            Page::Jobs => plural(self.jobs.len(), "scheduled prompt", "scheduled prompts"),
        }
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let title = match &self.page {
            Page::Journal => Local::now().format("%A, %-d %B").to_string(),
            page => page_title(page).1,
        };
        let waiting = self.page == Page::Journal && !self.sorting() && self.count(&View::Inbox) > 0;
        let sort = waiting.then(|| {
            Button::new("sort-now")
                .text()
                .small()
                .text_color(cx.theme().link)
                .label("Sort Now")
                .on_click(cx.listener(|this, _, _, cx| this.sort_now(cx)))
        });
        v_flex()
            .pt(px(12.))
            .gap(px(2.))
            .child(div().text_size(px(28.)).line_height(px(36.)).font_bold().truncate().child(title))
            .child(
                h_flex()
                    .h(px(22.))
                    .gap_2()
                    .text_size(px(13.))
                    .text_color(cx.theme().muted_foreground)
                    .child(self.subtitle())
                    .children(sort),
            )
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
                _ => self.row(item, view, today, cx).into_any_element(),
            });
        }
        if rows.is_empty() {
            let (icon, title, hint) = match view {
                View::Today => (
                    IconName::Sun,
                    "Nothing due today",
                    format!("Enjoy the calm. {} writes down anything new.", keys("N")),
                ),
                View::Upcoming => (
                    IconName::CalendarDays,
                    "Nothing in the next two weeks",
                    "Dated tasks and events show up here.".into(),
                ),
                View::Inbox => (IconName::Inbox, "Everything is sorted", String::new()),
                View::Notes => (
                    IconName::StickyNote,
                    "No notes yet",
                    "Thoughts, ideas and references from your journal end up here.".into(),
                ),
                View::Tasks => (
                    IconName::CircleCheck,
                    "No open tasks",
                    "Anything to do in your journal lands here, grouped by area.".into(),
                ),
                View::Deleted => {
                    (IconName::Trash, "Nothing deleted", "Deleted notes and tasks wait here for 30 days.".into())
                }
                View::Brief | View::Area(_) => (IconName::Hash, "Nothing open here", String::new()),
            };
            return empty_state(icon, title, &hint, cx).into_any_element();
        }
        // Pulled out by the rows' padding, so that their marks line up with the title.
        v_flex().when(self.editor.is_none(), |d| d.mx(px(-8.))).children(rows).into_any_element()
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
        let purge = icon_button(("purge", ix), IconName::Trash, "Delete Forever").on_click({
            let title = title.clone();
            cx.listener(move |this, _, window, cx| this.confirm_purge(id, &title, window, cx))
        });
        let theme = cx.theme();
        h_flex()
            .min_h(px(46.))
            .py(px(6.))
            .pl(px(8.))
            .gap(px(10.))
            .border_b_1()
            .border_color(theme.border)
            .child(h_flex().w(px(18.)).flex_shrink_0().justify_center().child(kind_icon(item.kind, cx)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(title))
                    .child(div().text_size(px(12.)).text_color(theme.muted_foreground).child(deleted)),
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
                .ok_text("Delete Forever")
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

    fn row(&self, item: &Item, view: &View, today: NaiveDate, cx: &mut Context<Self>) -> impl IntoElement {
        let id = item.id;
        let mark = self.mark(item, cx);
        let due = match (view, item.due.as_deref().and_then(|due| due.split_once('T'))) {
            (View::Upcoming, time) => time.map(|(_, time)| quiet(time, cx)),
            _ => self.due(item, today, cx),
        };
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let preview = plain(item.body.lines().find(|l| !l.trim().is_empty()).unwrap_or_default());
        let show_area = self.editor.is_none() && matches!(view, View::Today | View::Upcoming);
        h_flex()
            .id(("item", id as usize))
            .min_h(px(38.))
            .py(px(7.))
            .px(px(8.))
            .gap(px(10.))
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
                        d.child(div().text_size(px(12.)).text_color(muted).truncate().child(preview))
                    }),
            )
            .children(item.area.as_deref().filter(|_| show_area).map(|area| area_label(area, cx)))
            .children(due)
            .on_click(cx.listener(move |this, _, window, cx| this.open(id, window, cx)))
            .context_menu(self.item_menu(item, cx))
    }

    /// The right-click menu of an item.
    pub(super) fn item_menu(
        &self,
        item: &Item,
        cx: &mut Context<Self>,
    ) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + use<> {
        let (id, kind, done, workspace) = (item.id, item.kind, item.done, cx.entity().downgrade());
        move |menu, _, _| {
            let act = |act: fn(&mut Self, i64, bool, &mut Window, &mut Context<Self>)| {
                let workspace = workspace.clone();
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    workspace.update(cx, |this, cx| act(this, id, done, window, cx)).ok();
                }
            };
            let tick = PopupMenuItem::new(if done { "Mark as Not Done" } else { "Mark as Done" })
                .on_click(act(|this, id, done, _, cx| this.set_done(id, !done, cx)));
            menu.item(PopupMenuItem::new("Open").on_click(act(|this, id, _, window, cx| this.open(id, window, cx))))
                .map(|menu| if kind == Kind::Task { menu.item(tick) } else { menu })
                .separator()
                .item(
                    PopupMenuItem::new("Delete")
                        .danger()
                        .on_click(act(|this, id, _, window, cx| this.delete(vec![id], window, cx))),
                )
        }
    }

    /// What stands before an item's title: a checkbox for a task, an icon for the rest.
    pub(super) fn mark(&self, item: &Item, cx: &mut Context<Self>) -> AnyElement {
        match item.kind {
            Kind::Task => self.check(item.id, item.done, cx).into_any_element(),
            kind => kind_icon(kind, cx).into_any_element(),
        }
    }

    pub(super) fn due(&self, item: &Item, today: NaiveDate, cx: &App) -> Option<Div> {
        let due = item.due.as_deref()?;
        let late = item.kind == Kind::Task && !item.done && due < today.to_string().as_str();
        Some(quiet(&when(due, today), cx).when(late, |d| d.text_color(cx.theme().link).font_medium()))
    }

    fn check(&self, id: i64, done: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let accent = theme.primary;
        div()
            .id(("done", id as usize))
            .size(px(16.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(if done { accent } else { theme.muted_foreground.opacity(0.7) })
            .when(done, |d| {
                d.bg(accent).child(Icon::new(IconName::Check).size(px(11.)).text_color(theme.primary_foreground))
            })
            .hover(|d| d.border_color(accent))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.set_done(id, !done, cx);
            }))
    }
}

fn kind_icon(kind: Kind, cx: &App) -> Icon {
    let icon = match kind {
        Kind::Task => IconName::CircleCheck,
        Kind::Event => IconName::Calendar,
        Kind::Inbox => IconName::CircleDashed,
        Kind::Note | Kind::Brief => IconName::StickyNote,
    };
    Icon::new(icon).size(px(15.)).text_color(cx.theme().muted_foreground)
}

fn quiet(text: &str, cx: &App) -> Div {
    div().flex_shrink_0().text_size(px(12.)).text_color(cx.theme().muted_foreground).child(text.to_string())
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn group_of(view: &View, item: &Item, today: NaiveDate) -> Option<String> {
    match view {
        View::Tasks => Some(item.area.clone().unwrap_or_else(|| "No Area".into())),
        View::Upcoming => item.due.as_deref().map(|due| day(&due[..10], today, "%A, %-d %B")),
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
