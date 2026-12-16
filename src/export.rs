use std::collections::HashSet;
use std::fs;
use std::path::Path;

use anyhow::Result;
use chrono::Local;

use crate::store::{Store, View};

/// Writes every note as `<area>/<title>.md` under `dir`, and returns how many.
pub fn export(store: &Store, dir: &Path) -> Result<usize> {
    let notes = store.list(&View::Notes, Local::now().date_naive())?;
    let mut taken = HashSet::new();
    for note in &notes {
        let folder = dir.join(file_name(note.area.as_deref().unwrap_or_default(), "No area"));
        fs::create_dir_all(&folder)?;
        let name = file_name(&note.title, "Untitled");
        let path = (1..)
            .map(|n| folder.join(if n == 1 { format!("{name}.md") } else { format!("{name} ({n}).md") }))
            .find(|path| taken.insert(path.clone()))
            .expect("an unused name");
        let title = if note.title.trim().is_empty() { "Untitled" } else { &note.title };
        fs::write(path, format!("# {title}\n\n{}\n", note.body))?;
    }
    Ok(notes.len())
}

fn file_name(text: &str, fallback: &str) -> String {
    let name: String =
        text.chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '-' } else { c }).collect();
    let name = name.trim().trim_start_matches('.').trim();
    if name.is_empty() { fallback.to_string() } else { name.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Kind, NewItem};

    fn notebook(notes: &[(&str, Option<&str>)]) -> Store {
        let s = Store::memory().unwrap();
        for (title, area) in notes {
            let note = NewItem {
                kind: Kind::Note,
                title: title.to_string(),
                body: Some("body".into()),
                area: area.map(Into::into),
                due: None,
                ext: None,
            };
            s.add(&note).unwrap();
        }
        s
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("notepad-export-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn exports_notes_by_area() {
        let dir = folder("areas");
        let s = notebook(&[("Same", Some("Home")), ("Same", Some("Home")), ("Other", None)]);
        assert_eq!(export(&s, &dir).unwrap(), 3);
        assert!(fs::read_to_string(dir.join("Home/Same.md")).unwrap().starts_with("# Same"));
        assert!(dir.join("Home/Same (2).md").exists());
        assert!(dir.join("No area/Other.md").exists());
    }

    #[test]
    fn export_sanitizes_names() {
        let dir = folder("names");
        let s = notebook(&[("../etc/passwd", None), ("a/b", Some("x/y")), ("", None)]);
        export(&s, &dir).unwrap();
        assert!(dir.join("No area/-etc-passwd.md").exists());
        assert!(dir.join("x-y/a-b.md").exists());
        assert!(dir.join("No area/Untitled.md").exists());
    }
}
