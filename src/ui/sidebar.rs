use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::style::{area_color, heading, icon_button};
use super::{Page, Workspace};
use crate::store::View;

pub const VIEWS: [(&str, IconName, View); 5] = [
    ("Today", IconName::Sun, View::Today),
    ("Upcoming", IconName::CalendarDays, View::Upcoming),
    ("Inbox", IconName::Inbox, View::Inbox),
    ("Notes", IconName::StickyNote, View::Notes),
    ("Tasks", IconName::CircleCheck, View::Tasks),
];

impl Workspace {
    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let views: Vec<_> = VIEWS
            .iter()
            .enumerate()
            .map(|(ix, (label, icon, view))| {
                self.nav(ix, Icon::new(*icon).into_any_element(), label, Page::Items(view.clone()), cx)
            })
            .collect();
        let areas: Vec<_> = self
            .areas
            .iter()
            .enumerate()
            .map(|(ix, area)| {
                let dot = div().size_2().rounded_full().bg(area_color(area, cx)).into_any_element();
                self.nav(VIEWS.len() + ix, dot, area, Page::Items(View::Area(area.clone())), cx)
            })
            .collect();
        let trash = Icon::new(IconName::Trash).into_any_element();
        let deleted = self.nav(usize::MAX - 1, trash, "Recently deleted", Page::Items(View::Deleted), cx);
        let jobs = self.nav(usize::MAX, Icon::new(IconName::Clock).into_any_element(), "Jobs", Page::Jobs, cx);
        let theme = cx.theme();
        v_flex()
            .w(px(240.))
            .h_full()
            .flex_shrink_0()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.sidebar_border)
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .p_2()
                    .gap_px()
                    .overflow_y_scrollbar()
                    .children(views)
                    .when(!areas.is_empty(), |d| d.child(heading("Areas", cx)).children(areas)),
            )
            .child(v_flex().p_2().gap_px().child(deleted).child(jobs).children(self.activity(cx)))
    }

    fn nav(&self, ix: usize, icon: AnyElement, label: &str, page: Page, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let count = match &page {
            Page::Items(view) => self.counts.get(view).copied().unwrap_or_default(),
            Page::Jobs => 0,
        };
        h_flex()
            .id(("nav", ix))
            .h_8()
            .px_2()
            .gap_2()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|d| d.bg(theme.sidebar_accent))
            .when(self.page == page, |d| d.bg(theme.sidebar_accent).font_medium())
            .child(h_flex().w_4().justify_center().text_color(theme.muted_foreground).child(icon))
            .child(div().flex_1().truncate().child(label.to_string()))
            .when(count > 0, |d| d.child(div().text_xs().text_color(theme.muted_foreground).child(count.to_string())))
            .on_click(cx.listener(move |this, _, window, cx| this.go(page.clone(), window, cx)))
    }

    fn activity(&self, cx: &mut Context<Self>) -> Option<Div> {
        let theme = cx.theme();
        let row = h_flex().gap_2().px_2().py_1p5().rounded(px(6.)).bg(theme.background).text_xs();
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
            row.text_color(theme.link)
                .child(Icon::new(IconName::CircleAlert).size_3p5().flex_shrink_0())
                .child(div().flex_1().line_clamp(4).child(error))
                .child(dismiss),
        )
    }
}
