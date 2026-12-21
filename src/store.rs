use std::{path::Path, time::Duration};

use anyhow::{Context, Result, bail};
use chrono::{Days, Local, NaiveDate, NaiveDateTime};
use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ToSql, ValueRef};
use rusqlite::{Connection, OptionalExtension, Params, Row, params, params_from_iter};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const STAMP: &str = "%Y-%m-%dT%H:%M:%S";
/// The `ext` of a journal note is this, then its date.
pub const JOURNAL: &str = "journal:";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS items (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    area TEXT,
    due TEXT,
    done INTEGER NOT NULL DEFAULT 0,
    ext TEXT UNIQUE,
    created TEXT NOT NULL,
    updated TEXT NOT NULL,
    pinned INTEGER NOT NULL DEFAULT 0,
    deleted TEXT,
    entry TEXT,
    source INTEGER
);
CREATE TABLE IF NOT EXISTS drafts (id INTEGER PRIMARY KEY, text TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS jobs (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    schedule TEXT NOT NULL,
    prompt TEXT NOT NULL,
    last_run TEXT,
    last_status TEXT,
    created TEXT NOT NULL
);";

/// Whether something split from the item is still there, which keeps the item's words in the journal.
const HAS_SPLIT: &str = "EXISTS (SELECT 1 FROM items AS s WHERE s.source = items.id AND s.deleted IS NULL)";

const COLS: &str = "id, kind, title, body, area, due, done, ext, created, updated, pinned, deleted, entry, source";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Inbox,
    Task,
    Note,
    Event,
    Brief,
}

impl Kind {
    const ALL: [Kind; 5] = [Kind::Inbox, Kind::Task, Kind::Note, Kind::Event, Kind::Brief];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Inbox => "inbox",
            Kind::Task => "task",
            Kind::Note => "note",
            Kind::Event => "event",
            Kind::Brief => "brief",
        }
    }
}

impl ToSql for Kind {
    fn to_sql(&self, a: Assign) -> rusqlite::Result<()> {
        self.as_str().to_sql(a)
    }
}

impl FromSql for Kind {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let s = value.as_str()?;
        Kind::ALL.into_iter().find(|k| k.as_str() == s).ok_or(FromSqlError::InvalidType)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Item {
    pub id: i64,
    pub kind: Kind,
    pub title: String,
    pub body: String,
    pub area: Option<String>,
    pub due: Option<String>,
    pub done: bool,
    pub ext: Option<String>,
    pub created: String,
    pub updated: String,
    pub pinned: bool,
    pub deleted: Option<String>,
    /// The words the user wrote, for an item that began as a journal entry.
    pub entry: Option<String>,
    /// The entry this was split from.
    pub source: Option<i64>,
}

/// A journal entry: the item it became, and the further ones split from it. The item may be deleted, as the
/// entry stays while anything it became does.
#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    #[serde(flatten)]
    pub item: Item,
    pub split: Vec<Item>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct NewItem {
    pub kind: Kind,
    pub title: String,
    pub body: Option<String>,
    pub area: Option<String>,
    /// YYYY-MM-DD or YYYY-MM-DDTHH:MM in local time.
    pub due: Option<String>,
    /// Id or URL of what this item mirrors (calendar event, email, Keep note). Adding the same ext again updates that item.
    pub ext: Option<String>,
    /// The id of the inbox item this was split from, when one held several things.
    pub source: Option<i64>,
}

impl NewItem {
    /// An unsorted journal entry: its first line is the title, the rest is the body.
    pub fn entry(text: &str) -> Self {
        let (title, body) = text.split_once('\n').map_or((text, None), |(title, body)| (title, Some(body.to_string())));
        Self { title: title.to_string(), body, ..Default::default() }
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct Patch {
    pub kind: Option<Kind>,
    pub title: Option<String>,
    pub body: Option<String>,
    /// An empty string clears it.
    pub area: Option<String>,
    /// YYYY-MM-DD or YYYY-MM-DDTHH:MM in local time. An empty string clears it.
    pub due: Option<String>,
    pub done: Option<bool>,
    pub pinned: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum View {
    Inbox,
    Today,
    Upcoming,
    Tasks,
    Notes,
    Brief,
    Deleted,
    Area(String),
}

#[derive(Clone, Debug, Serialize)]
pub struct Job {
    pub id: i64,
    pub name: String,
    pub schedule: String,
    pub prompt: String,
    pub last_run: Option<String>,
    pub last_status: Option<String>,
    pub created: String,
}

pub struct Store(Connection);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::init(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA journal_mode = WAL;")?;
        conn.execute_batch(SCHEMA)?;
        let columns: Vec<String> = conn
            .prepare("SELECT name FROM pragma_table_info('items')")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for (column, definition, fill) in [
            ("pinned", "INTEGER NOT NULL DEFAULT 0", ""),
            ("deleted", "TEXT", ""),
            (
                "entry",
                "TEXT",
                "UPDATE items SET entry = title || iif(body = '', '', char(10) || body) WHERE kind = 'inbox'",
            ),
            ("source", "INTEGER", ""),
        ] {
            if !columns.iter().any(|c| c == column) {
                conn.execute_batch(&format!(
                    "BEGIN; ALTER TABLE items ADD COLUMN {column} {definition}; {fill}; COMMIT;"
                ))?;
            }
        }
        Ok(Self(conn))
    }

    pub fn list(&self, view: &View, today: NaiveDate) -> Result<Vec<Item>> {
        let (filter, order, args) = filter(view, today);
        self.items(&format!("WHERE {filter} ORDER BY {order}, id"), params_from_iter(args))
    }

    pub fn count(&self, view: &View, today: NaiveDate) -> Result<usize> {
        let (filter, _, args) = filter(view, today);
        let sql = format!("SELECT COUNT(*) FROM items WHERE {filter}");
        let count: i64 = self.0.query_row(&sql, params_from_iter(args), |r| r.get(0))?;
        Ok(count as usize)
    }

    pub fn search(&self, query: &str) -> Result<Vec<Item>> {
        let like = format!("%{query}%");
        self.items(
            "WHERE deleted IS NULL AND (title LIKE ?1 OR body LIKE ?1 OR entry LIKE ?1) ORDER BY updated DESC LIMIT 50",
            [like],
        )
    }

    /// The latest journal entries, newest first.
    pub fn journal(&self, limit: usize) -> Result<Vec<Entry>> {
        let entries =
            format!("entry IS NOT NULL AND (deleted IS NULL OR {HAS_SPLIT}) ORDER BY created DESC, id DESC LIMIT ?1");
        let mut split = self.items(
            &format!("WHERE deleted IS NULL AND source IN (SELECT id FROM items WHERE {entries}) ORDER BY id"),
            [limit as i64],
        )?;
        let items = self.items(&format!("WHERE {entries}"), [limit as i64])?;
        let entry = |item: Item| {
            let split = split.extract_if(.., |i| i.source == Some(item.id)).collect();
            Entry { item, split }
        };
        Ok(items.into_iter().map(entry).collect())
    }

    /// What is typed in the journal but not added yet.
    pub fn draft(&self) -> Result<String> {
        Ok(self.0.query_row("SELECT text FROM drafts", [], |r| r.get(0)).optional()?.unwrap_or_default())
    }

    pub fn set_draft(&self, text: &str) -> Result<()> {
        self.0.execute("INSERT OR REPLACE INTO drafts (id, text) VALUES (1, ?1)", [text])?;
        Ok(())
    }

    pub fn get(&self, id: i64) -> Result<Item> {
        self.items("WHERE id = ?1", [id])?.pop().with_context(|| format!("no item {id}"))
    }

    pub fn areas(&self) -> Result<Vec<String>> {
        let mut stmt = self.0.prepare(
            "SELECT DISTINCT area FROM items
             WHERE deleted IS NULL AND area IS NOT NULL AND NOT done AND kind IN ('task', 'note', 'event') ORDER BY area",
        )?;
        Ok(stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add(&self, new: &NewItem) -> Result<i64> {
        let due = match &new.due {
            Some(d) => normalize_due(d)?,
            None => None,
        };
        let body = new.body.as_deref().unwrap_or_default();
        let id = self.0.query_row(
            "INSERT INTO items (kind, title, body, area, due, ext, created, updated, entry, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, ?9)
             ON CONFLICT (ext) DO UPDATE SET kind = excluded.kind, title = excluded.title, body = excluded.body,
                 area = excluded.area, due = excluded.due, updated = excluded.updated,
                 entry = coalesce(entry, excluded.entry), source = coalesce(source, excluded.source)
             RETURNING id",
            params![
                new.kind,
                new.title,
                body,
                new.area.as_deref().and_then(non_empty),
                due,
                new.ext.as_deref().and_then(non_empty),
                now(),
                (new.kind == Kind::Inbox).then(|| words(&new.title, body)),
                new.source
            ],
            |r| r.get(0),
        )?;
        Ok(id)
    }

    pub fn update(&self, id: i64, patch: &Patch) -> Result<Item> {
        let mut item = self.get(id)?;
        let unsorted = item.kind == Kind::Inbox || item.entry.is_none();
        if let Some(kind) = patch.kind {
            item.kind = kind;
        }
        if let Some(title) = &patch.title {
            item.title = title.clone();
        }
        if let Some(body) = &patch.body {
            item.body = body.clone();
        }
        if let Some(area) = &patch.area {
            item.area = non_empty(area);
        }
        if let Some(due) = &patch.due {
            item.due = normalize_due(due)?;
        }
        if let Some(done) = patch.done {
            item.done = done;
        }
        if let Some(pinned) = patch.pinned {
            item.pinned = pinned;
        }
        if unsorted && item.kind == Kind::Inbox {
            item.entry = Some(words(&item.title, &item.body));
        }
        self.0.execute(
            "UPDATE items SET kind = ?2, title = ?3, body = ?4, area = ?5, due = ?6, done = ?7, pinned = ?8,
                 updated = ?9, entry = ?10
             WHERE id = ?1",
            params![
                id,
                item.kind,
                item.title,
                item.body,
                item.area,
                item.due,
                item.done,
                item.pinned,
                now(),
                item.entry
            ],
        )?;
        self.get(id)
    }

    /// Inserts the item, or brings back the one with the same `ext`, keeping what it holds.
    pub fn ensure(&self, new: &NewItem) -> Result<i64> {
        let id = self.0.query_row(
            "INSERT INTO items (kind, title, body, area, ext, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
             ON CONFLICT (ext) DO UPDATE SET deleted = NULL
             RETURNING id",
            params![
                new.kind,
                new.title,
                new.body.as_deref().unwrap_or_default(),
                new.area.as_deref().and_then(non_empty),
                new.ext.as_deref().and_then(non_empty),
                now()
            ],
            |r| r.get(0),
        )?;
        Ok(id)
    }

    pub fn find_title(&self, title: &str) -> Result<Option<i64>> {
        let sql =
            "SELECT id FROM items WHERE deleted IS NULL AND title = ?1 COLLATE NOCASE ORDER BY updated DESC LIMIT 1";
        Ok(self.0.query_row(sql, [title], |r| r.get(0)).optional()?)
    }

    /// Moves the item to Recently Deleted.
    pub fn delete(&self, id: i64) -> Result<()> {
        self.0.execute("UPDATE items SET deleted = ?2 WHERE id = ?1", params![id, now()])?;
        Ok(())
    }

    pub fn undelete(&self, id: i64) -> Result<()> {
        self.0.execute("UPDATE items SET deleted = NULL WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Removes the note if it holds nothing: no text, and no title other than a journal's date.
    pub fn discard_if_blank(&self, id: i64) -> Result<bool> {
        let removed = self.0.execute(
            "DELETE FROM items WHERE id = ?1 AND kind = 'note' AND entry IS NULL AND trim(body, char(32, 9, 10, 13)) = ''
             AND (trim(title, char(32, 9, 10, 13)) = '' OR ext LIKE ?2 || '%')",
            params![id, JOURNAL],
        )?;
        Ok(removed > 0)
    }

    pub fn purge(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM items WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn purge_deleted_before(&self, cutoff: &str) -> Result<usize> {
        Ok(self.0.execute(&format!("DELETE FROM items WHERE deleted < ?1 AND NOT {HAS_SPLIT}"), [cutoff])?)
    }

    /// True the first time it is called on a new notebook.
    pub fn take_fresh(&self) -> Result<bool> {
        let version: i64 = self.0.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        self.0.execute_batch("PRAGMA user_version = 1;")?;
        Ok(version == 0)
    }

    pub fn data_version(&self) -> Result<i64> {
        Ok(self.0.query_row("PRAGMA data_version", [], |r| r.get(0))?)
    }

    pub fn jobs(&self) -> Result<Vec<Job>> {
        let mut stmt = self
            .0
            .prepare("SELECT id, name, schedule, prompt, last_run, last_status, created FROM jobs ORDER BY id")?;
        let jobs = stmt.query_map([], |r| {
            Ok(Job {
                id: r.get(0)?,
                name: r.get(1)?,
                schedule: r.get(2)?,
                prompt: r.get(3)?,
                last_run: r.get(4)?,
                last_status: r.get(5)?,
                created: r.get(6)?,
            })
        })?;
        Ok(jobs.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_job(&self, name: &str, schedule: &str, prompt: &str) -> Result<i64> {
        self.0.execute(
            "INSERT INTO jobs (name, schedule, prompt, created) VALUES (?1, ?2, ?3, ?4)",
            params![name, schedule, prompt, now()],
        )?;
        Ok(self.0.last_insert_rowid())
    }

    pub fn remove_job(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM jobs WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn record_run(&self, id: i64, at: &str, status: &str) -> Result<()> {
        self.0.execute("UPDATE jobs SET last_run = ?2, last_status = ?3 WHERE id = ?1", params![id, at, status])?;
        Ok(())
    }

    fn items(&self, clause: &str, args: impl Params) -> Result<Vec<Item>> {
        let mut stmt = self.0.prepare(&format!("SELECT {COLS} FROM items {clause}"))?;
        Ok(stmt.query_map(args, item)?.collect::<rusqlite::Result<_>>()?)
    }
}

fn filter(view: &View, today: NaiveDate) -> (String, &'static str, Vec<String>) {
    let (t, end) = (today.to_string(), (today + Days::new(14)).to_string());
    let (filter, order, args) = match view {
        View::Inbox => ("kind = 'inbox'", "created", vec![]),
        View::Today => (
            "NOT done AND ((kind = 'task' AND substr(due, 1, 10) <= ?1) OR (kind = 'event' AND substr(due, 1, 10) = ?1))",
            "due",
            vec![t],
        ),
        View::Upcoming => {
            ("NOT done AND kind IN ('task', 'event') AND substr(due, 1, 10) BETWEEN ?1 AND ?2", "due", vec![t, end])
        }
        View::Tasks => ("NOT done AND kind = 'task'", "area, due IS NULL, due", vec![]),
        View::Notes => ("kind = 'note'", "pinned DESC, area, updated DESC", vec![]),
        View::Brief => ("kind = 'brief'", "created DESC", vec![]),
        View::Deleted => ("TRUE", "deleted DESC", vec![]),
        View::Area(area) => (
            "NOT done AND kind IN ('task', 'note', 'event') AND area = ?1",
            "kind, due IS NULL, due",
            vec![area.clone()],
        ),
    };
    let alive = if *view == View::Deleted { "deleted IS NOT NULL" } else { "deleted IS NULL" };
    (format!("{alive} AND ({filter})"), order, args)
}

fn item(r: &Row) -> rusqlite::Result<Item> {
    Ok(Item {
        id: r.get(0)?,
        kind: r.get(1)?,
        title: r.get(2)?,
        body: r.get(3)?,
        area: r.get(4)?,
        due: r.get(5)?,
        done: r.get(6)?,
        ext: r.get(7)?,
        created: r.get(8)?,
        updated: r.get(9)?,
        pinned: r.get(10)?,
        deleted: r.get(11)?,
        entry: r.get(12)?,
        source: r.get(13)?,
    })
}

fn words(title: &str, body: &str) -> String {
    if body.is_empty() { title.to_string() } else { format!("{title}\n{body}") }
}

fn now() -> String {
    Local::now().format(STAMP).to_string()
}

fn non_empty(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn normalize_due(due: &str) -> Result<Option<String>> {
    let due = due.trim().replacen(' ', "T", 1);
    if due.is_empty() {
        return Ok(None);
    }
    if let Ok(d) = NaiveDate::parse_from_str(&due, "%Y-%m-%d") {
        return Ok(Some(d.to_string()));
    }
    for fmt in ["%Y-%m-%dT%H:%M", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(t) = NaiveDateTime::parse_from_str(&due, fmt) {
            return Ok(Some(t.format("%Y-%m-%dT%H:%M").to_string()));
        }
    }
    bail!("due must be YYYY-MM-DD or YYYY-MM-DDTHH:MM, got {due:?}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn new(kind: Kind, title: &str, due: Option<&str>) -> NewItem {
        NewItem { kind, title: title.into(), due: due.map(Into::into), ..Default::default() }
    }

    #[test]
    fn entries_keep_their_words() {
        let s = Store::memory().unwrap();
        let text = "dentist tue 9, ask about the crown\n\nidea: a sourdough newsletter";
        let id = s.add(&NewItem::entry(text)).unwrap();
        assert_eq!(s.get(id).unwrap().entry.as_deref(), Some(text));
        assert_eq!(s.get(id).unwrap().title, "dentist tue 9, ask about the crown");
        let title = |title: &str| Patch { title: Some(title.into()), ..Default::default() };
        let edited = s.update(id, &title("dentist wed 9")).unwrap();
        assert_eq!(edited.entry.as_deref(), Some("dentist wed 9\n\nidea: a sourdough newsletter"));
        let sorted = s.update(id, &Patch { kind: Some(Kind::Event), ..title("Dentist") }).unwrap();
        assert_eq!(sorted.entry, edited.entry);
        assert_eq!(s.update(id, &title("Dentist, 9:00")).unwrap().entry, edited.entry);
        let back = s.update(id, &Patch { kind: Some(Kind::Inbox), ..Default::default() }).unwrap();
        assert_eq!(back.entry, edited.entry);
    }

    #[test]
    fn journal_groups_what_an_entry_became() {
        let s = Store::memory().unwrap();
        let first = s.add(&NewItem::entry("first")).unwrap();
        let second = s.add(&NewItem::entry("second, and more")).unwrap();
        s.add(&new(Kind::Note, "never an entry", None)).unwrap();
        let more = s.add(&NewItem { source: Some(second), ..new(Kind::Task, "more", None) }).unwrap();
        let gone = s.add(&NewItem { source: Some(second), ..new(Kind::Task, "gone", None) }).unwrap();
        s.delete(gone).unwrap();
        let ids = |limit| {
            let journal = s.journal(limit).unwrap();
            journal.iter().map(|e| (e.item.id, e.split.iter().map(|i| i.id).collect())).collect::<Vec<(_, Vec<_>)>>()
        };
        assert_eq!(ids(10), [(second, vec![more]), (first, vec![])]);
        assert_eq!(ids(1), [(second, vec![more])]);
    }

    #[test]
    fn words_stay_while_anything_they_became_does() {
        let s = Store::memory().unwrap();
        let entry = s.add(&NewItem::entry("a run, and book the physio")).unwrap();
        let physio = s.add(&NewItem { source: Some(entry), ..new(Kind::Task, "Book the physio", None) }).unwrap();
        s.delete(entry).unwrap();
        let journal = s.journal(10).unwrap();
        assert_eq!((journal.len(), journal[0].split.len()), (1, 1));
        assert!(journal[0].item.deleted.is_some());
        assert_eq!(s.purge_deleted_before("2999-01-01T00:00:00").unwrap(), 0);
        s.delete(physio).unwrap();
        assert!(s.journal(10).unwrap().is_empty());
        assert_eq!(s.purge_deleted_before("2999-01-01T00:00:00").unwrap(), 2);
    }

    #[test]
    fn search_finds_the_words() {
        let s = Store::memory().unwrap();
        let id = s.add(&NewItem::entry("ring the tooth people")).unwrap();
        s.update(id, &Patch { kind: Some(Kind::Task), title: Some("Call the dentist".into()), ..Default::default() })
            .unwrap();
        assert_eq!(s.search("tooth people").unwrap()[0].id, id);
    }

    #[test]
    fn draft_survives() {
        let s = Store::memory().unwrap();
        assert_eq!(s.draft().unwrap(), "");
        s.set_draft("half a thou").unwrap();
        s.set_draft("half a thought").unwrap();
        assert_eq!(s.draft().unwrap(), "half a thought");
    }

    #[test]
    fn ext_upserts() {
        let s = Store::memory().unwrap();
        let a = s
            .add(&NewItem { ext: Some("cal:1".into()), ..new(Kind::Event, "Dentist", Some("2026-12-15T09:00")) })
            .unwrap();
        let b = s
            .add(&NewItem { ext: Some("cal:1".into()), ..new(Kind::Event, "Dentist moved", Some("2026-12-15T10:00")) })
            .unwrap();
        assert_eq!(a, b);
        assert_eq!(s.get(a).unwrap().title, "Dentist moved");
    }

    #[test]
    fn views() {
        let s = Store::memory().unwrap();
        s.add(&new(Kind::Inbox, "raw", None)).unwrap();
        s.add(&new(Kind::Task, "overdue", Some("2026-12-14"))).unwrap();
        s.add(&new(Kind::Task, "today", Some("2026-12-15T08:00"))).unwrap();
        s.add(&new(Kind::Event, "past event", Some("2026-12-14T10:00"))).unwrap();
        s.add(&new(Kind::Event, "in two weeks", Some("2026-12-29"))).unwrap();
        s.add(&new(Kind::Event, "too far", Some("2026-12-30"))).unwrap();
        let titles = |v| s.list(&v, d("2026-12-15")).unwrap().into_iter().map(|i| i.title).collect::<Vec<_>>();
        assert_eq!(titles(View::Inbox), ["raw"]);
        assert_eq!(titles(View::Today), ["overdue", "today"]);
        assert_eq!(titles(View::Upcoming), ["today", "in two weeks"]);
    }

    #[test]
    fn done_tasks_leave_today() {
        let s = Store::memory().unwrap();
        let id = s.add(&new(Kind::Task, "t", Some("2026-12-15"))).unwrap();
        s.update(id, &Patch { done: Some(true), ..Default::default() }).unwrap();
        assert!(s.list(&View::Today, d("2026-12-15")).unwrap().is_empty());
    }

    #[test]
    fn due_is_validated() {
        let s = Store::memory().unwrap();
        let id = s.add(&new(Kind::Task, "t", None)).unwrap();
        assert!(s.update(id, &Patch { due: Some("tomorrow".into()), ..Default::default() }).is_err());
        let i = s.update(id, &Patch { due: Some("2026-12-16 10:00".into()), ..Default::default() }).unwrap();
        assert_eq!(i.due.as_deref(), Some("2026-12-16T10:00"));
        let i = s.update(id, &Patch { due: Some("".into()), ..Default::default() }).unwrap();
        assert_eq!(i.due, None);
    }

    #[test]
    fn counts_match_lists() {
        let s = Store::memory().unwrap();
        s.add(&new(Kind::Task, "a", Some("2026-12-15"))).unwrap();
        s.add(&new(Kind::Task, "b", Some("2026-12-14"))).unwrap();
        s.add(&new(Kind::Note, "c", None)).unwrap();
        for v in [View::Today, View::Upcoming, View::Inbox, View::Notes, View::Tasks] {
            assert_eq!(s.count(&v, d("2026-12-15")).unwrap(), s.list(&v, d("2026-12-15")).unwrap().len());
        }
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("notepad-{name}-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    #[test]
    fn migrates_v2_notebooks() {
        let path = temp("v2");
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            "CREATE TABLE items (id INTEGER PRIMARY KEY, kind TEXT NOT NULL, title TEXT NOT NULL, body TEXT NOT NULL DEFAULT '',
                area TEXT, due TEXT, done INTEGER NOT NULL DEFAULT 0, ext TEXT UNIQUE, created TEXT NOT NULL, updated TEXT NOT NULL);
             INSERT INTO items (kind, title, created, updated) VALUES ('note', 'old', '2026-12-01T00:00:00', '2026-12-01T00:00:00');
             INSERT INTO items (kind, title, body, created, updated)
                VALUES ('inbox', 'raw', 'more', '2026-12-01T00:00:00', '2026-12-01T00:00:00');",
        )
        .unwrap();
        drop(c);
        let s = Store::open(&path).unwrap();
        let notes = s.list(&View::Notes, d("2026-12-15")).unwrap();
        assert_eq!((notes[0].title.as_str(), notes[0].pinned, notes[0].deleted.clone()), ("old", false, None));
        let journal = s.journal(10).unwrap();
        assert_eq!(journal.iter().map(|e| e.item.entry.as_deref()).collect::<Vec<_>>(), [Some("raw\nmore")]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn deleted_items_leave_every_view() {
        let s = Store::memory().unwrap();
        let task = s.add(&NewItem { area: Some("Home".into()), ..new(Kind::Task, "t", Some("2026-12-15")) }).unwrap();
        let note = s.add(&NewItem { area: Some("Home".into()), ..new(Kind::Note, "n", None) }).unwrap();
        s.delete(task).unwrap();
        s.delete(note).unwrap();
        assert!(s.list(&View::Today, d("2026-12-15")).unwrap().is_empty());
        assert!(s.list(&View::Notes, d("2026-12-15")).unwrap().is_empty());
        assert!(s.areas().unwrap().is_empty() && s.search("n").unwrap().is_empty());
        assert_eq!(s.count(&View::Deleted, d("2026-12-15")).unwrap(), 2);
        s.undelete(note).unwrap();
        assert_eq!(s.list(&View::Notes, d("2026-12-15")).unwrap().len(), 1);
    }

    #[test]
    fn purge_removes_old_deletions() {
        let s = Store::memory().unwrap();
        let id = s.add(&new(Kind::Note, "n", None)).unwrap();
        s.delete(id).unwrap();
        assert_eq!(s.purge_deleted_before("2000-01-01T00:00:00").unwrap(), 0);
        assert_eq!(s.purge_deleted_before("2999-01-01T00:00:00").unwrap(), 1);
        assert!(s.get(id).is_err());
    }

    #[test]
    fn discards_only_blank_notes() {
        let s = Store::memory().unwrap();
        let journal = NewItem { ext: Some(format!("{JOURNAL}2026-12-15")), ..new(Kind::Note, "Tuesday", None) };
        let blank = [s.add(&new(Kind::Note, " ", None)).unwrap(), s.ensure(&journal).unwrap()];
        let text = NewItem { body: Some("\n text".into()), ..new(Kind::Note, "", None) };
        let kept = [
            s.add(&text).unwrap(),
            s.add(&new(Kind::Note, "Title", None)).unwrap(),
            s.add(&new(Kind::Task, "", None)).unwrap(),
            s.add(&NewItem::entry("words")).unwrap(),
        ];
        let emptied =
            Patch { kind: Some(Kind::Note), title: Some("".into()), body: Some("".into()), ..Default::default() };
        s.update(kept[3], &emptied).unwrap();
        assert!(blank.iter().all(|&id| s.discard_if_blank(id).unwrap() && s.get(id).is_err()));
        assert!(kept.iter().all(|&id| !s.discard_if_blank(id).unwrap() && s.get(id).is_ok()));
    }

    #[test]
    fn ensure_keeps_content() {
        let s = Store::memory().unwrap();
        let journal = NewItem { ext: Some("journal:2026-12-15".into()), ..new(Kind::Note, "Tuesday", None) };
        let id = s.ensure(&journal).unwrap();
        s.update(id, &Patch { body: Some("hello".into()), ..Default::default() }).unwrap();
        s.delete(id).unwrap();
        assert_eq!(s.ensure(&journal).unwrap(), id);
        let item = s.get(id).unwrap();
        assert_eq!((item.body.as_str(), item.deleted), ("hello", None));
    }

    #[test]
    fn pinned_notes_come_first() {
        let s = Store::memory().unwrap();
        s.add(&NewItem { area: Some("A".into()), ..new(Kind::Note, "first", None) }).unwrap();
        let b = s.add(&NewItem { area: Some("B".into()), ..new(Kind::Note, "pinned", None) }).unwrap();
        s.update(b, &Patch { pinned: Some(true), ..Default::default() }).unwrap();
        assert_eq!(s.list(&View::Notes, d("2026-12-15")).unwrap()[0].title, "pinned");
    }

    #[test]
    fn find_title_ignores_case_and_deleted() {
        let s = Store::memory().unwrap();
        let id = s.add(&new(Kind::Note, "Sourdough", None)).unwrap();
        assert_eq!(s.find_title("sourdough").unwrap(), Some(id));
        s.delete(id).unwrap();
        assert_eq!(s.find_title("Sourdough").unwrap(), None);
    }

    #[test]
    fn fresh_only_once() {
        let s = Store::memory().unwrap();
        assert!(s.take_fresh().unwrap());
        assert!(!s.take_fresh().unwrap());
    }

    #[test]
    fn two_connections_write() {
        let path = std::env::temp_dir().join(format!("notepad-test-{}.db", std::process::id()));
        let (a, b) = (Store::open(&path).unwrap(), Store::open(&path).unwrap());
        let v = a.data_version().unwrap();
        b.add(&new(Kind::Inbox, "from mcp", None)).unwrap();
        a.add(&new(Kind::Inbox, "from ui", None)).unwrap();
        assert_ne!(a.data_version().unwrap(), v);
        assert_eq!(a.list(&View::Inbox, d("2026-12-15")).unwrap().len(), 2);
        let _ = std::fs::remove_file(&path);
    }
}
