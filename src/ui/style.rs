use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::theme::{Theme, ThemeSet};
use gpui_kit::component::{ActiveTheme, Icon, Root, Sizable, StyledExt, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

const MAC: bool = cfg!(target_os = "macos");

/// The height of each column's toolbar.
pub const TOOLBAR: Pixels = px(52.);
/// The width of the sidebar.
pub const SIDEBAR: Pixels = px(232.);
/// The width of the list when an item is open beside it.
pub const LIST: Pixels = px(336.);
/// The Brief and Agent columns narrow from the one to the other when space is short.
pub const PANEL: Pixels = px(360.);
pub const PANEL_MIN: Pixels = px(280.);
/// The least room for a page on its own, and for an open item.
pub const PAGE_MIN: Pixels = px(420.);
pub const EDITOR_MIN: Pixels = px(300.);
/// Where the traffic lights go to sit centred in a toolbar.
pub const TRAFFIC_LIGHTS: Point<Pixels> = Point { x: px(20.), y: px(19.) };
/// The room the Brief and Agent buttons take at the right end of the last toolbar.
pub const TOGGLES: Pixels = px(64.);

/// Red, orange, yellow, green, teal, blue, purple and brown, as the system tunes them for each mode.
const AREAS_LIGHT: [u32; 8] = [0xFF3B30, 0xFF9500, 0xE5B700, 0x34C759, 0x00B3BF, 0x0A84FF, 0xAF52DE, 0xA2845E];
const AREAS_DARK: [u32; 8] = [0xFF453A, 0xFF9F0A, 0xFFD60A, 0x30D158, 0x40C8E0, 0x409CFF, 0xBF5AF2, 0xAC8E68];

pub fn apply_theme(window: &mut Window, cx: &mut App) {
    let set: ThemeSet = serde_json::from_str(include_str!("theme.json")).expect("valid theme.json");
    let [mut light, mut dark]: [_; 2] = set.themes.try_into().expect("a light and a dark theme");
    if !MAC && cx.text_system().all_font_names().iter().any(|font| font == "Inter") {
        light.font_family = Some("Inter".into());
        dark.font_family = Some("Inter".into());
    }
    let theme = Theme::global_mut(cx);
    theme.light_theme = Rc::new(light);
    theme.dark_theme = Rc::new(dark);
    Theme::change(window.appearance(), Some(window), cx);
    if MAC {
        // The root paints the page colour behind everything, which would hide the blur behind the sidebar.
        window.defer(cx, |window, cx| {
            Root::update(window, cx, |root, _, cx| {
                root.style().background = Some(transparent_black().into());
                cx.notify();
            });
        });
    }
}

/// What the window shows behind the sidebar.
pub fn window_background() -> WindowBackgroundAppearance {
    if MAC { WindowBackgroundAppearance::Blurred } else { WindowBackgroundAppearance::Opaque }
}

pub fn sidebar_color(cx: &App) -> Hsla {
    cx.theme().sidebar.opacity(if MAC { 0.72 } else { 1. })
}

/// A column's toolbar. It moves the window, and the first column's leaves room for the traffic lights.
pub fn toolbar(first: bool, window: &Window) -> TitleBar {
    let lights = MAC && first && !window.is_fullscreen();
    TitleBar::new()
        .window_controls(false)
        .h(TOOLBAR)
        .pl(px(if lights { 84. } else { 12. }))
        .pr(px(12.))
        .border_b_0()
        .bg(transparent_black())
}

pub fn area_color(area: &str, cx: &App) -> Hsla {
    let hue = area.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b.into())) % 8;
    rgb(if cx.theme().is_dark() { AREAS_DARK } else { AREAS_LIGHT }[hue]).into()
}

pub fn area_dot(area: &str, cx: &App) -> Div {
    div().size(px(8.)).flex_shrink_0().rounded_full().bg(area_color(area, cx))
}

pub fn area_label(area: &str, cx: &App) -> Div {
    h_flex()
        .gap(px(5.))
        .max_w(px(140.))
        .flex_shrink_0()
        .text_size(px(12.))
        .text_color(cx.theme().muted_foreground)
        .child(area_dot(area, cx))
        .child(div().truncate().child(area.to_string()))
}

pub fn heading(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .pt(px(18.))
        .pb(px(4.))
        .px(px(8.))
        .text_size(px(11.))
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

pub fn empty_state(icon: IconName, title: &str, hint: &str, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    v_flex()
        .m_auto()
        .py_16()
        .px_4()
        .items_center()
        .text_center()
        .gap_1()
        .child(Icon::new(icon).size(px(30.)).mb_2().text_color(muted.opacity(0.7)))
        .child(div().text_size(px(15.)).font_semibold().child(title.to_string()))
        .when(!hint.is_empty(), |d| d.child(div().text_size(px(13.)).text_color(muted).child(hint.to_string())))
}

pub fn icon_button(id: impl Into<ElementId>, icon: IconName, tooltip: &str) -> Button {
    Button::new(id).ghost().small().icon(Icon::new(icon)).tooltip(tooltip.to_string())
}

/// A shortcut as the platform writes it: `keys("Shift N")` is "⇧⌘N" or "Ctrl Shift N".
pub fn keys(keys: &str) -> String {
    match (MAC, keys.strip_prefix("Shift ")) {
        (true, Some(key)) => format!("⇧⌘{key}"),
        (true, None) => format!("⌘{keys}"),
        (false, _) => format!("Ctrl {keys}"),
    }
}
