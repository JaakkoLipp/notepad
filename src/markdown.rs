use std::ops::Range;

pub const NOTE_LINK: &str = "note:";

/// Flips the `[ ]`/`[x]` marker at `marker`, or returns `None` if the text there is not a marker.
pub fn toggle_task(text: &str, marker: Range<usize>, checked: bool) -> Option<String> {
    if !matches!(text.get(marker.clone())?, "[ ]" | "[x]" | "[X]") {
        return None;
    }
    let mut toggled = text.to_string();
    toggled.replace_range(marker, if checked { "[x]" } else { "[ ]" });
    Some(toggled)
}

/// Turns `[[Title]]` into a Markdown link to the `note:` URL of that title.
pub fn wiki_links(text: &str) -> String {
    let (mut out, mut last) = (String::with_capacity(text.len()), 0);
    for (range, title) in links(text) {
        out.push_str(&text[last..range.start]);
        out.push_str(&format!("[{title}](<{NOTE_LINK}{title}>)"));
        last = range.end;
    }
    out + &text[last..]
}

/// Maps an offset in `wiki_links(source)` back to `source`.
pub fn source_offset(source: &str, offset: usize) -> usize {
    let mut shift = 0;
    for (range, title) in links(source) {
        let start = range.start + shift;
        if offset < start {
            break;
        }
        let len = 2 * title.len() + NOTE_LINK.len() + 6;
        if offset < start + len {
            return (range.start + offset - start + 1).min(range.end);
        }
        shift += len - range.len();
    }
    offset - shift
}

/// The `[[Title]]` links in `text`, with their ranges.
fn links(text: &str) -> impl Iterator<Item = (Range<usize>, &str)> {
    let mut from = 0;
    std::iter::from_fn(move || {
        while let Some(start) = text[from..].find("[[").map(|i| from + i) {
            let after = &text[start + 2..];
            let title = after.find("]]").map(|end| &after[..end]);
            match title.filter(|t| !t.is_empty() && !t.contains(['[', ']', '<', '>', '\n'])) {
                Some(title) => {
                    from = start + title.len() + 4;
                    return Some((start..from, title));
                }
                None => from = start + 2,
            }
        }
        None
    })
}

/// Markdown as plain text for previews: no heading or quote marks, bold or link brackets, and
/// symbols for list and checklist items.
pub fn plain(text: &str) -> String {
    let lines = text.lines().map(|line| {
        let line = line.trim_start().trim_start_matches(['#', '>']).trim_start();
        let marks = [("- [ ] ", "☐ "), ("- [x] ", "☑ "), ("- [X] ", "☑ "), ("- ", "• "), ("* ", "• ")];
        let (mark, line) =
            marks.iter().find_map(|(md, mark)| Some((*mark, line.strip_prefix(md)?))).unwrap_or(("", line));
        mark.to_string() + &line.replace("**", "").replace("[[", "").replace("]]", "")
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// How many checklist items are ticked, and how many there are.
pub fn checklist(text: &str) -> (usize, usize) {
    let marks = text.lines().filter_map(|line| line.trim_start().strip_prefix("- [")?.get(..2));
    marks.fold((0, 0), |(done, all), mark| match mark {
        "x]" | "X]" => (done + 1, all + 1),
        " ]" => (done, all + 1),
        _ => (done, all),
    })
}

pub fn line_start(text: &str, offset: usize) -> usize {
    text.get(..offset).unwrap_or(text).rfind('\n').map_or(0, |i| i + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggles_task_markers() {
        assert_eq!(toggle_task("- [ ] milk\n- [x] eggs", 2..5, true).unwrap(), "- [x] milk\n- [x] eggs");
        assert_eq!(toggle_task("- [ ] milk\n- [x] eggs", 13..16, false).unwrap(), "- [ ] milk\n- [ ] eggs");
    }

    #[test]
    fn ignores_stale_ranges() {
        assert_eq!(toggle_task("- [ ] milk", 6..9, true), None);
        assert_eq!(toggle_task("- [", 2..5, true), None);
    }

    #[test]
    fn renders_wiki_links() {
        assert_eq!(
            wiki_links("See [[Sourdough schedule]] and [[x"),
            "See [Sourdough schedule](<note:Sourdough schedule>) and [[x"
        );
    }

    #[test]
    fn skips_unsafe_wiki_titles() {
        assert_eq!(wiki_links("[[a<b]] [[c\nd]] [[]]"), "[[a<b]] [[c\nd]] [[]]");
    }

    #[test]
    fn maps_rendered_offsets_back() {
        let source = "See [[Bread]] and [[x [[A]] now\n- [ ] y";
        let rendered = wiki_links(source);
        for text in ["See", "Bread", " and [[x", " now", "[ ]", "y"] {
            assert_eq!(source_offset(source, rendered.find(text).unwrap()), source.find(text).unwrap(), "{text}");
        }
        assert_eq!(source_offset(source, rendered.find("note:Bread").unwrap()), source.find(" and").unwrap());
    }

    #[test]
    fn previews_as_plain_text() {
        let note = "## Loaf\n> keep **warm**\n- [ ] feed\n- [x] buy\n* see [[Gift ideas]]";
        assert_eq!(plain(note), "Loaf\nkeep warm\n☐ feed\n☑ buy\n• see Gift ideas");
    }

    #[test]
    fn counts_checklist_items() {
        assert_eq!(checklist("- [x] a\n  - [ ] b\n- [X] c\n- [y] d\ntext"), (2, 3));
        assert_eq!(checklist("no tasks"), (0, 0));
    }

    #[test]
    fn finds_line_start() {
        assert_eq!(line_start("ab\ncd", 4), 3);
        assert_eq!(line_start("ab", 1), 0);
    }
}
