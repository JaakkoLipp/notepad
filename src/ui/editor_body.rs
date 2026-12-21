use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::Textarea;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::text::{TaskToggleEvent, TextView};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::editor::{Editor, EditorEvent, stamp};
use super::style::icon_button;
use crate::markdown::{NOTE_LINK, line_start, source_offset, toggle_task, wiki_links};
use crate::store::Patch;

pub const BODY: &str = "NoteBody";

#[derive(Clone, Copy)]
pub enum Format {
    Prefix(&'static str),
    Wrap(&'static str, &'static str),
}

pub const BOLD: Format = Format::Wrap("**", "**");
pub const ITALIC: Format = Format::Wrap("_", "_");
pub const CHECKLIST: Format = Format::Prefix("- [ ] ");

const TOOLS: [(IconName, &str, Format); 8] = [
    (IconName::Heading2, "Heading", Format::Prefix("## ")),
    (IconName::Bold, "Bold", BOLD),
    (IconName::Italic, "Italic", ITALIC),
    (IconName::List, "List", Format::Prefix("- ")),
    (IconName::ListChecks, "Checklist", CHECKLIST),
    (IconName::TextQuote, "Quote", Format::Prefix("> ")),
    (IconName::Code, "Code", Format::Wrap("`", "`")),
    (IconName::Link, "Link to a Note", Format::Wrap("[[", "]]")),
];

impl Editor {
    pub(super) fn body_view(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.read { self.read_view(cx) } else { self.edit_view(cx).into_any_element() }
    }

    pub(super) fn footer(&self, cx: &App) -> Div {
        let words = self.item.body.split_whitespace();
        let words = words.filter(|w| w.contains(char::is_alphanumeric) && !matches!(*w, "[x]" | "[X]")).count();
        h_flex()
            .h(px(32.))
            .px(px(28.))
            .justify_between()
            .text_size(px(11.))
            .text_color(cx.theme().muted_foreground)
            .child(stamp(&self.item.updated, "Edited %-d %b, %H:%M"))
            .child(format!("{words} {}", if words == 1 { "word" } else { "words" }))
    }

    pub(super) fn format(&mut self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        self.body.update(cx, |body, cx| {
            let range = body.selected_range();
            match format {
                Format::Prefix(mark) => {
                    let start = line_start(&body.value(), range.start);
                    body.set_selections(vec![(start..start, false)], cx);
                    body.insert(mark, window, cx);
                    body.set_selections(vec![(range.start + mark.len()..range.end + mark.len(), false)], cx);
                }
                Format::Wrap(open, close) => {
                    let selected = body.selected_value();
                    body.replace(format!("{open}{selected}{close}"), window, cx);
                    if selected.is_empty() {
                        let cursor = range.start + open.len();
                        body.set_selections(vec![(cursor..cursor, false)], cx);
                    }
                }
            }
            body.focus(window, cx);
        });
    }

    fn toggle_task(&mut self, event: &TaskToggleEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (marker, start) = (event.marker_range(), source_offset(&self.item.body, event.marker_range().start));
        if let Some(body) = toggle_task(&self.item.body, start..start + marker.len(), event.checked()) {
            self.body.update(cx, |state, cx| state.set_value(body.clone(), window, cx));
            self.save(Patch { body: Some(body), ..Default::default() }, cx);
        }
    }

    /// Switches to Edit with the text selected in Read, such as a double-clicked word, selected.
    fn edit_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.text.read(cx).selected_source_range();
        self.set_mode(false, window, cx);
        if let Some(range) = selected {
            let range = source_offset(&self.item.body, range.start)..source_offset(&self.item.body, range.end);
            self.body.update(cx, |body, cx| body.set_selections(vec![(range, false)], cx));
        }
    }

    fn read_view(&self, cx: &mut Context<Self>) -> AnyElement {
        self.text.update(cx, |text, cx| text.set_text(&wiki_links(&self.item.body), cx));
        let (editor, links) = (cx.entity().downgrade(), cx.entity().downgrade());
        let text = TextView::new(&self.text)
            .on_task_toggle(move |event, window, cx| {
                editor.update(cx, |this, cx| this.toggle_task(event, window, cx)).ok();
            })
            .on_link_click(move |url, _, _, cx| match url.strip_prefix(NOTE_LINK) {
                Some(title) => {
                    links.update(cx, |_, cx| cx.emit(EditorEvent::OpenTitle(title.to_string()))).ok();
                }
                None => cx.open_url(url),
            });
        let empty = self.item.body.trim().is_empty();
        let theme = cx.theme();
        let backlinks = self.backlinks.iter().enumerate().map(|(ix, item)| {
            let id = item.id;
            Button::new(("backlink", ix))
                .ghost()
                .small()
                .icon(Icon::new(IconName::FileText))
                .label(if item.title.is_empty() { "Untitled".into() } else { item.title.clone() })
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(EditorEvent::Open(id))))
        });
        v_flex()
            .id("read")
            .text_size(px(15.))
            .flex_1()
            .min_h_0()
            .pb_6()
            .on_click(cx.listener(|_, event: &ClickEvent, window, cx| {
                if event.click_count() >= 2 {
                    cx.defer_in(window, |this, window, cx| this.edit_selection(window, cx));
                }
            }))
            .map(|d| match empty {
                true => d.child(div().text_color(theme.muted_foreground).child("Start writing…")),
                false => d.child(text),
            })
            .when(!self.backlinks.is_empty(), |d| {
                d.child(
                    v_flex()
                        .pt_8()
                        .gap_1()
                        .items_start()
                        .child(div().text_xs().font_medium().text_color(theme.muted_foreground).child("Linked From"))
                        .children(backlinks),
                )
            })
            .overflow_y_scrollbar()
            .into_any_element()
    }

    fn edit_view(&self, cx: &mut Context<Self>) -> Div {
        let tools = TOOLS.iter().enumerate().map(|(ix, &(icon, label, format))| {
            icon_button(("format", ix), icon, label)
                .on_click(cx.listener(move |this, _, window, cx| this.format(format, window, cx)))
        });
        v_flex().flex_1().min_h_0().gap_1().child(h_flex().ml(px(-6.)).gap(px(2.)).children(tools)).child(
            div()
                .flex_1()
                .min_h_0()
                .mx(px(-12.))
                .key_context(BODY)
                .child(Textarea::new(&self.body).appearance(false).h_full().text_size(px(15.)).line_height(px(24.))),
        )
    }
}
