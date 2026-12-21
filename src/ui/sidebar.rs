use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::style::{SIDEBAR, area_dot, heading, icon_button, keys, sidebar_color, toolbar};
use super::{Page, QuickFind, Workspace};
use crate::store::View;

pub const PAGES: [(&str, IconName, Page); 5] = [
    ("Journal", IconName::NotebookPen, Page::Journal),
    ("Today", IconName::Sun, Page::Items(View::Today)),
    ("Upcoming", IconName::CalendarDays, Page::Items(View::Upcoming)),
    ("Tasks", IconName::CircleCheck, Page::Items(View::Tasks)),
    ("Notes", IconName::StickyNote, Page::Items(View::Notes)),
];

impl Workspace {
    pub(super) fn sidebar(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let pages: Vec<_> =
            PAGES.iter().map(|(label, icon, page)| self.nav(icon_mark(*icon, cx), label, page.clone(), cx)).collect();
        let areas: Vec<_> = self
            .areas
            .iter()
            .map(|area| {
                let dot = area_dot(area, cx).into_any_element();
                self.nav(dot, area, Page::Items(View::Area(area.clone())), cx)
            })
            .collect();
        let deleted = self.nav(icon_mark(IconName::Trash, cx), "Recently Deleted", Page::Items(View::Deleted), cx);
        let jobs = self.nav(icon_mark(IconName::Clock, cx), "Jobs", Page::Jobs, cx);
        let hide = icon_button("hide-sidebar", IconName::PanelLeft, &format!("Hide Sidebar  {}", keys("\\")))
            .on_click(cx.listener(|this, _, window, cx| this.toggle_sidebar(window, cx)));
        let theme = cx.theme();
        let search = h_flex()
            .id("quick-find")
            .mx(px(10.))
            .mb(px(8.))
            .h(px(28.))
            .px(px(8.))
            .gap(px(6.))
            .rounded(px(7.))
            .bg(theme.foreground.opacity(0.06))
            .hover(|d| d.bg(theme.foreground.opacity(0.09)))
            .text_size(px(13.))
            .text_color(theme.muted_foreground)
            .cursor_pointer()
            .child(Icon::new(IconName::Search).size(px(14.)))
            .child(div().flex_1().child("Search"))
            .child(div().text_size(px(11.)).child(keys("K")))
            .on_click(|_, window, cx| window.dispatch_action(Box::new(QuickFind), cx));
        v_flex()
            .id("sidebar")
            .w(SIDEBAR)
            .h_full()
            .flex_shrink_0()
            .bg(sidebar_color(cx))
            .border_r_1()
            .border_color(theme.sidebar_border)
            .child(toolbar(true, window).child(h_flex().w_full().justify_end().child(hide)))
            .child(search)
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .px(px(10.))
                    .gap_px()
                    .overflow_y_scrollbar()
                    .children(pages)
                    .when(!areas.is_empty(), |d| d.child(heading("Areas", cx)).children(areas)),
            )
            .child(v_flex().p(px(10.)).gap_px().child(deleted).child(jobs).children(self.activity(cx)))
    }

    fn nav(&self, mark: AnyElement, label: &str, page: Page, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let count = match &page {
            Page::Journal => self.count(&View::Inbox),
            Page::Items(view) => self.count(view),
            Page::Jobs => 0,
        };
        h_flex()
            .id(SharedString::from(match &page {
                Page::Items(View::Area(area)) => format!("area-{area}"),
                _ => format!("nav-{label}"),
            }))
            .h(px(28.))
            .px(px(8.))
            .gap(px(8.))
            .rounded(px(7.))
            .text_size(px(13.))
            .cursor_pointer()
            .hover(|d| d.bg(theme.foreground.opacity(0.05)))
            .when(self.page == page, |d| d.bg(theme.sidebar_accent).font_medium())
            .child(h_flex().w(px(18.)).flex_shrink_0().justify_center().child(mark))
            .child(div().flex_1().min_w_0().truncate().child(label.to_string()))
            .when(count > 0, |d| {
                d.child(div().text_size(px(12.)).text_color(theme.muted_foreground).child(count.to_string()))
            })
            .on_click(cx.listener(move |this, _, window, cx| this.go(page.clone(), window, cx)))
    }

    /// What the AI is doing, or what went wrong.
    fn activity(&self, cx: &mut Context<Self>) -> Option<Div> {
        let theme = cx.theme();
        let row = h_flex().mt(px(6.)).gap_2().px(px(8.)).py(px(6.)).rounded(px(7.)).text_size(px(12.));
        let row = row.bg(theme.foreground.opacity(0.05));
        if let Some(first) = self.busy.first() {
            let text = match self.busy.len() {
                1 => format!("{first}…"),
                n => format!("{first}, and {} more…", n - 1),
            };
            let spinner = Spinner::new().xsmall().color(theme.muted_foreground);
            return Some(row.text_color(theme.muted_foreground).child(spinner).child(div().flex_1().child(text)));
        }
        let error = self.error.clone()?;
        let dismiss = icon_button("dismiss-error", IconName::X, "Dismiss").on_click(cx.listener(|this, _, _, cx| {
            this.error = None;
            cx.notify();
        }));
        Some(
            row.items_start()
                .text_color(theme.link)
                .child(Icon::new(IconName::CircleAlert).size(px(14.)).mt(px(2.)).flex_shrink_0())
                .child(div().flex_1().min_w_0().line_clamp(4).child(error))
                .child(dismiss),
        )
    }
}

fn icon_mark(icon: IconName, cx: &App) -> AnyElement {
    Icon::new(icon).size(px(16.)).text_color(cx.theme().link).into_any_element()
}
