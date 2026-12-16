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
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("[[") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let title = after.find("]]").map(|end| &after[..end]);
        match title.filter(|t| !t.is_empty() && !t.contains(['[', ']', '<', '>', '\n'])) {
            Some(title) => {
                out.push_str(&format!("[{title}](<{NOTE_LINK}{title}>)"));
                rest = &after[title.len() + 2..];
            }
            None => {
                out.push_str("[[");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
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
    fn finds_line_start() {
        assert_eq!(line_start("ab\ncd", 4), 3);
        assert_eq!(line_start("ab", 1), 0);
    }
}
