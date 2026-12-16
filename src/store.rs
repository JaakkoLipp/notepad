use std::{path::Path, time::Duration};

use anyhow::{Context, Result, bail};
use chrono::{Days, Local, NaiveDate, NaiveDateTime};
use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ToSql, ValueRef};
use rusqlite::{Connection, Params, Row, params, params_from_iter};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const STAMP: &str = "%Y-%m-%dT%H:%M:%S";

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
    updated TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS jobs (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    schedule TEXT NOT NULL,
    prompt TEXT NOT NULL,
    last_run TEXT,
    last_status TEXT,
    created TEXT NOT NULL
);";

const COLS: &str = "id, kind, title, body, area, due, done, ext, created, updated";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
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
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct NewItem {
    pub kind: Kind,
    pub title: String,
    pub body: Option<String>,
    pub area: Option<String>,
    /// YYYY-MM-DD or YYYY-MM-DDTHH:MM in local time.
    pub due: Option<String>,
    /// Id or URL of what this item mirrors (calendar event, email, Keep note). Adding the same ext again updates that item.
    pub ext: Option<String>,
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
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum View {
    Inbox,
    Today,
    Upcoming,
    Tasks,
    Notes,
    Brief,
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
        self.items("WHERE title LIKE ?1 OR body LIKE ?1 ORDER BY updated DESC LIMIT 50", [like])
    }

    pub fn get(&self, id: i64) -> Result<Item> {
        self.items("WHERE id = ?1", [id])?.pop().with_context(|| format!("no item {id}"))
    }

    pub fn areas(&self) -> Result<Vec<String>> {
        let mut stmt = self.0.prepare(
            "SELECT DISTINCT area FROM items WHERE area IS NOT NULL AND NOT done AND kind IN ('task', 'note', 'event') ORDER BY area",
        )?;
        Ok(stmt.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add(&self, new: &NewItem) -> Result<i64> {
        let due = match &new.due {
            Some(d) => normalize_due(d)?,
            None => None,
        };
        let id = self.0.query_row(
            "INSERT INTO items (kind, title, body, area, due, ext, created, updated)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
             ON CONFLICT (ext) DO UPDATE SET kind = excluded.kind, title = excluded.title, body = excluded.body,
                 area = excluded.area, due = excluded.due, updated = excluded.updated
             RETURNING id",
            params![
                new.kind,
                new.title,
                new.body.as_deref().unwrap_or_default(),
                new.area.as_deref().and_then(non_empty),
                due,
                new.ext.as_deref().and_then(non_empty),
                now()
            ],
            |r| r.get(0),
        )?;
        Ok(id)
    }

    pub fn update(&self, id: i64, patch: &Patch) -> Result<Item> {
        let mut item = self.get(id)?;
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
        self.0.execute(
            "UPDATE items SET kind = ?2, title = ?3, body = ?4, area = ?5, due = ?6, done = ?7, updated = ?8 WHERE id = ?1",
            params![id, item.kind, item.title, item.body, item.area, item.due, item.done, now()],
        )?;
        self.get(id)
    }

    /// Puts a deleted item back under a new id, so it never overwrites a newer item.
    pub fn restore(&self, item: &Item) -> Result<i64> {
        self.0.execute(
            "INSERT INTO items (kind, title, body, area, due, done, ext, created, updated)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![item.kind, item.title, item.body, item.area, item.due, item.done, item.ext, item.created, now()],
        )?;
        Ok(self.0.last_insert_rowid())
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM items WHERE id = ?1", [id])?;
        Ok(())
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

fn filter(view: &View, today: NaiveDate) -> (&'static str, &'static str, Vec<String>) {
    let (t, end) = (today.to_string(), (today + Days::new(14)).to_string());
    match view {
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
        View::Notes => ("kind = 'note'", "area, updated DESC", vec![]),
        View::Brief => ("kind = 'brief'", "created DESC", vec![]),
        View::Area(area) => (
            "NOT done AND kind IN ('task', 'note', 'event') AND area = ?1",
            "kind, due IS NULL, due",
            vec![area.clone()],
        ),
    }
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
    })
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
        NewItem { kind, title: title.into(), body: None, area: None, due: due.map(Into::into), ext: None }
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

    #[test]
    fn restore_keeps_newer_items() {
        let s = Store::memory().unwrap();
        let id = s.add(&NewItem { area: Some("Home".into()), ..new(Kind::Note, "old", None) }).unwrap();
        let item = s.get(id).unwrap();
        s.delete(id).unwrap();
        s.add(&new(Kind::Note, "newer", None)).unwrap();
        let back = s.get(s.restore(&item).unwrap()).unwrap();
        assert_eq!(
            (back.title.as_str(), back.area.as_deref(), back.created.as_str()),
            ("old", Some("Home"), item.created.as_str())
        );
        assert_eq!(s.list(&View::Notes, d("2026-12-15")).unwrap().len(), 2);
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
