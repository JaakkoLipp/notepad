use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::theme::{Theme, ThemeSet};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

const TAGS_LIGHT: [(u32, u32); 8] = [
    (0xF3DED2, 0x94461F),
    (0xF1E5C6, 0x765510),
    (0xE0E8D8, 0x43603A),
    (0xD6E6E4, 0x335C5A),
    (0xDCE3EE, 0x3D5075),
    (0xE9DEEA, 0x664265),
    (0xF2DDDB, 0x874040),
    (0xEAE2D6, 0x64513D),
];
const TAGS_DARK: [(u32, u32); 8] = [
    (0x45291D, 0xF2B596),
    (0x40331A, 0xE9C77C),
    (0x2B3726, 0xA9C79A),
    (0x213634, 0x93CBC6),
    (0x25304A, 0xA9BDE6),
    (0x3A2A3A, 0xD7AED5),
    (0x432726, 0xEEA9A5),
    (0x3A3128, 0xD9C2A6),
];

pub fn apply_theme(window: &mut Window, cx: &mut App) {
    let set: ThemeSet = serde_json::from_str(include_str!("theme.json")).expect("valid theme.json");
    let [mut light, mut dark]: [_; 2] = set.themes.try_into().expect("a light and a dark theme");
    if cx.text_system().all_font_names().iter().any(|font| font == "Inter") {
        light.font_family = Some("Inter".into());
        dark.font_family = Some("Inter".into());
    }
    let theme = Theme::global_mut(cx);
    theme.light_theme = Rc::new(light);
    theme.dark_theme = Rc::new(dark);
    Theme::change(window.appearance(), Some(window), cx);
}

fn tag_colors(area: &str, cx: &App) -> (Hsla, Hsla) {
    let hue = area.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b.into())) % 8;
    let (bg, fg) = if cx.theme().is_dark() { TAGS_DARK } else { TAGS_LIGHT }[hue];
    (rgb(bg).into(), rgb(fg).into())
}

/// A mid-tone of the area's tag colours, for dots.
pub fn area_color(area: &str, cx: &App) -> Hsla {
    let (bg, fg) = tag_colors(area, cx);
    Hsla { l: (bg.l + fg.l) / 2., ..fg }
}

pub fn area_tag(area: &str, cx: &App) -> Tag {
    let (bg, fg) = tag_colors(area, cx);
    Tag::custom(bg, fg, bg).xsmall().max_w(px(140.)).child(div().truncate().child(area.to_string()))
}

pub fn heading(text: impl Into<SharedString>, cx: &App) -> Div {
    div().pt_4().pb_1().px_3().text_xs().font_semibold().text_color(cx.theme().muted_foreground).child(text.into())
}

pub fn empty_state(icon: IconName, title: &str, hint: &str, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    v_flex()
        .m_auto()
        .py_16()
        .items_center()
        .gap_2()
        .child(Icon::new(icon).size_8().text_color(muted))
        .child(div().font_medium().child(title.to_string()))
        .when(!hint.is_empty(), |d| d.child(div().text_sm().text_color(muted).child(hint.to_string())))
}

pub fn icon_button(id: impl Into<ElementId>, icon: IconName, tooltip: &str) -> Button {
    Button::new(id).ghost().small().icon(Icon::new(icon)).tooltip(tooltip.to_string())
}

pub fn keys(key: &str) -> String {
    if cfg!(target_os = "macos") { format!("⌘{key}") } else { format!("Ctrl {key}") }
}
