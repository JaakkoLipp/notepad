use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::store::{Kind, NewItem, Store};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Note {
    #[serde(default)]
    title: String,
    #[serde(default)]
    text_content: String,
    #[serde(default)]
    list_content: Vec<Check>,
    #[serde(default)]
    labels: Vec<Label>,
    #[serde(default)]
    is_trashed: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Check {
    text: String,
    is_checked: bool,
}

#[derive(Deserialize)]
struct Label {
    name: String,
}

pub fn import(store: &Store, dir: &Path) -> Result<usize> {
    let mut imported = 0;
    for entry in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let note: Note =
            serde_json::from_slice(&std::fs::read(&path)?).with_context(|| format!("{}", path.display()))?;
        if note.is_trashed {
            continue;
        }
        let body = match note.list_content.is_empty() {
            true => note.text_content,
            false => note
                .list_content
                .iter()
                .map(|c| format!("- [{}] {}", if c.is_checked { "x" } else { " " }, c.text))
                .collect::<Vec<_>>()
                .join("\n"),
        };
        let title = match note.title.trim() {
            "" => body.lines().next().unwrap_or("Untitled").chars().take(60).collect(),
            title => title.to_string(),
        };
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        store.add(&NewItem {
            kind: Kind::Note,
            title,
            body: Some(body),
            area: note.labels.into_iter().next().map(|l| l.name),
            ext: Some(format!("keep:{stem}")),
            ..Default::default()
        })?;
        imported += 1;
    }
    Ok(imported)
}
