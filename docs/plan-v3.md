# Notepad v3 (Notes) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make Notepad a good place to write notes, as described in `docs/notes.md`:
- direct new notes, and today's journal note;
- Edit and Read modes, clickable checklists, a formatting bar;
- `[[links]]` with backlinks;
- pins, the Notes filter and grouping, Recently deleted;
- AI actions on a note, and Markdown export.

**Architecture:** Notes stay Markdown text in SQLite. The editor gains a Read mode built on gpui-kit's
`TextView` (with `on_task_toggle` and `on_link_click`). Pure text transforms live in `src/markdown.rs`.
Soft delete and pins are two new columns, added to existing notebooks on open.

**Tech Stack:** As in v2, with no new crates. Text transforms use only the standard library.

**Spec:** `docs/notes.md` (and `docs/ui.md` for the visual system)

## Global Constraints

- **Copy, verbatim:**
  - "New note", "Filter notes", "Areas", "Recent", "Today's note";
  - "Recently deleted", "Moved to Recently deleted", "Restore", "Delete forever", "Linked from";
  - "Extract tasks", "Tidy up", "Summarize", "Suggest title and area";
  - "Export notes as Markdown", "Edit", "Read", "Untitled", "Start writing…".
- **Keys:**
  - anywhere: Ctrl/Cmd+Shift+N for a new note, Alt+↑/↓ for the previous and next item;
  - inside the editor (key context `NoteEditor`): Ctrl/Cmd+E for Edit/Read, Ctrl/Cmd+B for bold,
    Ctrl/Cmd+I for italic, Ctrl/Cmd+Shift+L for a checklist item.
- **Journal note:** title `%A %-d %B %Y`, area "Journal", `ext` `journal:YYYY-MM-DD` in local time.
- **Recently deleted:** removed for good after 30 days, when the app starts.
- **Export:**
  - the default folder is `dirs::document_dir()` (or home) followed by `Notepad`;
  - files are `<area or "No area">/<title or "Untitled">.md`;
  - duplicates get " (2)", " (3)" and so on.
- **Recent groups:** "Today", "Yesterday", "Previous 7 days", "Previous 30 days", then `%B %Y`.
- **Lists** reload at most every 300 ms after editor keystrokes.
- **Tests** cover only store, jobs, agent, markdown and export. `cargo fmt --check` and
  `cargo clippy --all-targets -- -D warnings` stay clean.

## Review Focus

1. **A checkbox clicked in Read after the AI changed the body** carries a range into stale text. The
   click must only flip a real `[ ]`/`[x]` marker, and otherwise change nothing. Covered by
   `markdown::tests::ignores_stale_ranges`.
2. **Link titles with `<`, `>`, `]` or a line break** must render as plain text and never break the
   Markdown. Covered by `markdown::tests::skips_unsafe_wiki_titles`.
3. **Exporting titles such as `../etc/passwd`, `a/b` or an empty title** must stay inside the folder,
   with readable names. Covered by `export::tests::export_sanitizes_names`.
4. **A new note with text only in its body** must be kept when closed; only notes with no title and
   no text are discarded. Task 4 checks this with the driver.
5. **A Notes filter with no matches** shows a kind empty state, and clearing the filter brings every
   note back. Task 5 checks this with the driver.

---

### Task 1: Store: pins, soft delete, ensure, find_title, migration; MCP get_item

**Files:**
- Modify: `src/store.rs`, `src/mcp.rs`

**Interfaces:**
- Produces:
  - `Item { .., pinned: bool, deleted: Option<String> }`
  - `Patch { .., pinned: Option<bool> }`
  - `View::Deleted`
  - `Store::delete(id)`, which is now soft and stamps `deleted`
  - `Store::undelete(id: i64) -> Result<()>`
  - `Store::purge(id: i64) -> Result<()>`
  - `Store::purge_deleted_before(cutoff: &str) -> Result<usize>`, with the cutoff in `STAMP` format
  - `Store::ensure(new: &NewItem) -> Result<i64>`: inserts by `ext`, or clears `deleted` on the
    existing row and leaves its content as it is
  - `Store::find_title(title: &str) -> Result<Option<i64>>`: case-insensitive, ignores deleted items,
    newest first

  `restore(&Item)` is removed. Every filter starts with `deleted IS NULL`. Notes are ordered by
  `pinned DESC, area, updated DESC`.
  - MCP tool: `get_item {id}`

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn migrates_v2_notebooks() {
    let path = temp("v2");
    let c = rusqlite::Connection::open(&path).unwrap();
    c.execute_batch("CREATE TABLE items (id INTEGER PRIMARY KEY, kind TEXT NOT NULL, title TEXT NOT NULL, body TEXT NOT NULL DEFAULT '', area TEXT, due TEXT, done INTEGER NOT NULL DEFAULT 0, ext TEXT UNIQUE, created TEXT NOT NULL, updated TEXT NOT NULL);
        INSERT INTO items (kind, title, created, updated) VALUES ('note', 'old', '2026-12-01T00:00:00', '2026-12-01T00:00:00');").unwrap();
    drop(c);
    let s = Store::open(&path).unwrap();
    let notes = s.list(&View::Notes, d("2026-12-15")).unwrap();
    assert_eq!((notes[0].title.as_str(), notes[0].pinned, notes[0].deleted.clone()), ("old", false, None));
}
#[test] fn deleted_items_leave_every_view() {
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
#[test] fn purge_removes_old_deletions() {
    let s = Store::memory().unwrap();
    let id = s.add(&new(Kind::Note, "n", None)).unwrap();
    s.delete(id).unwrap();
    assert_eq!(s.purge_deleted_before("2000-01-01T00:00:00").unwrap(), 0);
    assert_eq!(s.purge_deleted_before("2999-01-01T00:00:00").unwrap(), 1);
    assert!(s.get(id).is_err());
}
#[test] fn ensure_keeps_content() {
    let s = Store::memory().unwrap();
    let journal = NewItem { ext: Some("journal:2026-12-15".into()), ..new(Kind::Note, "Tuesday", None) };
    let id = s.ensure(&journal).unwrap();
    s.update(id, &Patch { body: Some("hello".into()), ..Default::default() }).unwrap();
    s.delete(id).unwrap();
    assert_eq!(s.ensure(&journal).unwrap(), id);
    let item = s.get(id).unwrap();
    assert_eq!((item.body.as_str(), item.deleted), ("hello", None));
}
#[test] fn pinned_notes_come_first() {
    let s = Store::memory().unwrap();
    s.add(&NewItem { area: Some("A".into()), ..new(Kind::Note, "first", None) }).unwrap();
    let b = s.add(&NewItem { area: Some("B".into()), ..new(Kind::Note, "pinned", None) }).unwrap();
    s.update(b, &Patch { pinned: Some(true), ..Default::default() }).unwrap();
    assert_eq!(s.list(&View::Notes, d("2026-12-15")).unwrap()[0].title, "pinned");
}
#[test] fn find_title_ignores_case_and_deleted() {
    let s = Store::memory().unwrap();
    let id = s.add(&new(Kind::Note, "Sourdough", None)).unwrap();
    assert_eq!(s.find_title("sourdough").unwrap(), Some(id));
    s.delete(id).unwrap();
    assert_eq!(s.find_title("Sourdough").unwrap(), None);
}
```

  Replace `restore_keeps_newer_items`, since `restore` is gone. `temp(name)` is a test helper that
  returns a unique path under `std::env::temp_dir()`.
- [ ] **Step 2: Run `cargo test store`.** Expected: compile errors.
- [ ] **Step 3: Implement it.**
  - **Migration:** `Store::init` reads `pragma_table_info('items')`, then runs
    `ALTER TABLE items ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0` and `ADD COLUMN deleted TEXT` for
    whichever is missing. `CREATE TABLE` already has both.
  - **`ensure`:** `INSERT … ON CONFLICT (ext) DO UPDATE SET deleted = NULL RETURNING id`.
  - **MCP:** add `get_item`.
- [ ] **Step 4: Run `cargo test`.** Expected: all pass.
- [ ] **Step 5: Commit** with the message "Store: pins, soft delete, ensure, find_title; MCP get_item".

### Task 2: Markdown helpers and export

**Files:**
- Create: `src/markdown.rs`, `src/export.rs`
- Modify: `src/main.rs` (`notepad export <dir>`)

**Interfaces:**
- Produces:
  - `markdown::NOTE_LINK: &str = "note:"`
  - `markdown::toggle_task(text: &str, marker: Range<usize>, checked: bool) -> Option<String>`
  - `markdown::wiki_links(text: &str) -> String`
  - `markdown::line_start(text: &str, offset: usize) -> usize`
  - `export::export(store: &Store, dir: &Path) -> Result<usize>`

- [ ] **Step 1: Write the failing tests:**

```rust
// markdown.rs
#[test] fn toggles_task_markers() {
    assert_eq!(toggle_task("- [ ] milk\n- [x] eggs", 2..5, true).unwrap(), "- [x] milk\n- [x] eggs");
    assert_eq!(toggle_task("- [ ] milk\n- [x] eggs", 13..16, false).unwrap(), "- [ ] milk\n- [ ] eggs");
}
#[test] fn ignores_stale_ranges() {
    assert_eq!(toggle_task("- [ ] milk", 6..9, true), None);
    assert_eq!(toggle_task("- [", 2..5, true), None);
}
#[test] fn renders_wiki_links() {
    assert_eq!(wiki_links("See [[Sourdough schedule]] and [[x"), "See [Sourdough schedule](<note:Sourdough schedule>) and [[x");
}
#[test] fn skips_unsafe_wiki_titles() {
    assert_eq!(wiki_links("[[a<b]] [[c\nd]] [[]]"), "[[a<b]] [[c\nd]] [[]]");
}
#[test] fn finds_line_start() {
    assert_eq!(line_start("ab\ncd", 4), 3);
    assert_eq!(line_start("ab", 1), 0);
}
// export.rs
#[test] fn exports_notes_by_area() {
    // two notes titled "Same" in Home and one "Other" with no area
    // → Home/Same.md, Home/Same (2).md and No area/Other.md; "Home/Same.md" starts with "# Same"; returns 3
}
#[test] fn export_sanitizes_names() {
    // titles "../etc/passwd", "a/b" and "" → files stay inside the folder:
    // "No area/..-etc-passwd.md", "No area/a-b.md", "No area/Untitled.md"
}
```

- [ ] **Step 2: Run `cargo test markdown export`.** Expected: compile errors.
- [ ] **Step 3: Implement them.**
  - **`toggle_task`:** checks that `text[marker]` is `[ ]`, `[x]` or `[X]` before replacing it.
  - **`wiki_links`:** turns `[[T]]` into `[T](<note:T>)` only when `T` is non-empty and contains no
    `[`, `]`, `<`, `>` or line break.
  - **Export names:** `/`, `\`, `:`, `*`, `?`, `"`, `<`, `>`, `|` and control characters become `-`; the
    result is trimmed, with a leading `.` turned into `-`.
  - **`main.rs`:** `export` prints "Exported N notes to <dir>".
- [ ] **Step 4: Run `cargo test`.** Expected: all pass.
- [ ] **Step 5: Commit** with the message "Markdown helpers and note export".

### Task 3: Editor: Read mode, checklists, links, formatting, pins, AI menu, live sync

**Files:**
- Modify: `src/ui/editor.rs`
- Create: `src/ui/editor_body.rs` (the Edit and Read bodies, formatting, footer)

**Interfaces:**
- Consumes: `markdown::*`, `Store::find_title`, `Store::search` and `Patch.pinned`.
- Produces:
  - `EditorEvent::{Changed, Closed, Deleted(Item), Open(i64), OpenTitle(String), Ask(String)}`
  - `Editor::id(&self) -> i64`
  - `Editor::sync(&mut self, item: Item, window, cx)`: updates every field that isn't focused
  - the actions `ToggleMode`, `Bold`, `Italic` and `Checklist`, bound in the `NoteEditor` context

- [ ] **Step 1: Build the modes.** The editor has `read: bool`, true when the body is non-empty on open.
  - **Top bar:** an Edit/Read `ButtonGroup`, a pin toggle (`Pin`/`PinOff`), a ✦ dropdown (the four AI
    actions as `Ask(prompt)`), "…" (Delete) and close.
- [ ] **Step 2: Build Read.** The body is
  `TextView::markdown(("note", id), wiki_links(body)).selectable(true)`.
  - **Checkboxes:** `on_task_toggle` calls `toggle_task`, saves the body and updates the textarea.
  - **Links:** `on_link_click` turns a `note:` URL into `OpenTitle`; other URLs go to `cx.open_url`.
  - **Double-click** switches to Edit.
  - **"Linked from":** notes whose body contains `[[title]]`, excluding this one, each opening with
    `Open(id)`.
- [ ] **Step 3: Build Edit.** A formatting bar above the textarea:
  - `Heading2` adds `## `, `List` adds `- `, `ListChecks` adds `- [ ] `, `TextQuote` adds `> `, each at
    the start of the line;
  - `Bold` wraps the selection in `**`, `Italic` in `_`, `Code` in a backtick, and `Link` in `[[`/`]]`.

  With no selection, the cursor lands between the marks.
- [ ] **Step 4: Build the footer and the rest.** The footer shows "N words". `sync` keeps the focused
  field as it is. Delete stays an event; the Workspace soft-deletes, as in Task 4.
- [ ] **Step 5: Verify** with the driver.
  - Open the sourdough note in Read and screenshot it.
  - Add `- [ ] a` in Edit, switch to Read, click the box and check the database.
  - Click a `[[link]]` and check the note it opens.
- [ ] **Step 6: Commit** with the message "Editor: Read mode, checklists, note links, formatting bar, pins, AI menu".

### Task 4: Workspace: new note, today's note, live sync, stepping, cleanups

**Files:**
- Modify: `src/ui/mod.rs`, `src/ui/runs.rs`, `src/ui/chat.rs` (`pub(super) fn ask`), `src/ui/style.rs`
  (mid-tone dots)

**Interfaces:**
- Consumes: `Store::ensure`, `undelete`, `purge`, `purge_deleted_before`, and the Task 3 events.
- Produces:
  - `Workspace::new_note(area: Option<String>, window, cx)`
  - `Workspace::open_journal(window, cx)`
  - `Workspace::ask(prompt: String, window, cx)`, which opens Agent and sends the prompt
  - the `NewNote`, `PrevItem` and `NextItem` actions

- [ ] **Step 1: New notes.** `new_note` uses the area of the current page when it is an area page.
  - **Closing:** `close()` purges a note whose title and body are both blank, then focuses the capture
    line.
- [ ] **Step 2: Today's note.** `open_journal` calls `ensure` with the journal constants from Global
  Constraints, then opens the note.
- [ ] **Step 3: Live sync.** The poll task runs with `spawn_in(window)`. When the `data_version` changes:
  - reload;
  - sync the open editor from `store.get(id)`;
  - close the editor if the item is gone.
- [ ] **Step 4: Editor events.**
  - **`Changed`:** schedules a reload in 300 ms; a newer change replaces the pending one.
  - **`Deleted`:** soft-deletes the item and shows the toast "Moved to Recently deleted" with Undo
    (`undelete`).
  - **`Open`:** opens that item.
  - **`OpenTitle`:** opens the note found by `find_title`, or creates it (in the current note's area)
    and opens it.
  - **`Ask`:** calls `ws.ask`.
- [ ] **Step 5: Stepping and clean-up.** Alt+↑/↓ steps through the order the page draws (see Task 5's
  `visible_items`), opening each item. On start-up, call `purge_deleted_before(now - 30 days)`.
- [ ] **Step 6: Verify.**
  - Ctrl+Shift+N, type only a body, close (Esc), then check that the note stays (Review Focus 4).
  - Ctrl+Shift+N, close at once, then check that the note is gone.
  - Open today's note twice and check there is one note.
  - Tidy up through fake claude and check the open note updates.
- [ ] **Step 7: Commit** with the message "New notes, today's note, live sync, Alt+arrows, delete to Recently deleted".

### Task 5: Notes page and page headers

**Files:**
- Create: `src/ui/notes.rs` (the filter, grouping, pinned section and cards, which move here from
  `page.rs`)
- Modify: `src/ui/page.rs`, `src/ui/mod.rs`

**Interfaces:**
- Produces:
  - `Workspace.notes_filter: Entity<InputState>` and `Workspace.by_recent: bool`
  - `Workspace::visible_items(&self, cx: &App) -> Vec<&Item>`, the order the page draws (for Notes:
    filtered, pinned first, then grouped)
  - `recent_group(updated: &str, today: NaiveDate) -> String`

- [ ] **Step 1: Header controls.**
  - **Notes:** a "Filter notes" input (`ListFilter` icon), an Areas/Recent `ButtonGroup`, and a primary
    "New note" button (icon only while an item is open).
  - **Area pages:** a "New note" button.
  - **Today:** a ghost "Today's note" button (`NotebookPen`).
- [ ] **Step 2: Build the Notes content.**
  - **Pinned** group first.
  - **Then** groups by area or by `recent_group`.
  - **Cards** show a `Pin` icon when pinned and a ✓-ratio line for checklists ("2/5").
  - **Empty filter result:** "No notes match" with the hint "Try another word, or clear the filter."
- [ ] **Step 3: Verify** with screenshots of Notes in Areas and Recent, a pinned card, the filter
  ("starter"), a filter with no match, and then clearing it (Review Focus 5).
- [ ] **Step 4: Commit** with the message "Notes page: filter, Areas/Recent, pinned first, header actions".

### Task 6: Recently deleted

**Files:**
- Modify: `src/ui/sidebar.rs`, `src/ui/page.rs`

- [ ] **Step 1: Sidebar.** "Recently deleted" (`Trash`) sits above Jobs, with its muted count.
  `page_title(View::Deleted)` is `(Trash, "Recently deleted")`, and the subtitle reads "Removed for good
  after 30 days".
- [ ] **Step 2: Rows.**
  - **Content:** the kind icon, the title in muted text, and "Deleted 16 Dec, 10:31".
  - **Restore:** a ghost button (`RotateCcw`).
  - **Delete forever:** a ghost button that opens an alert dialog: "Delete forever?" / "‘Title’ can't be
    restored.", with Cancel and OK. OK purges.
  - **Empty state:** "Nothing deleted" / "Deleted notes and tasks wait here for 30 days."
- [ ] **Step 3: Verify.** Delete a note, open Recently deleted, Restore it, delete it again, then Delete
  forever and confirm.
- [ ] **Step 4: Commit** with the message "Recently deleted page".

### Task 7: Quick find actions

**Files:**
- Modify: `src/ui/quick_find.rs`, `src/ui/mod.rs`

- [ ] **Step 1: Build the Actions group** (section 0), above Go to and Items: "New note", "Today's note"
  and "Export notes as Markdown". The new event is `QuickFindEvent::Do(QuickAction)`.
- [ ] **Step 2: Export.** It writes to `dirs::document_dir().unwrap_or(home)/Notepad`, then shows the
  toast "Exported N notes to <path>", or the error.
- [ ] **Step 3: Verify.** Press Ctrl+K, type "today", press Enter, and check that today's note opens.
  Then run Ctrl+K and the export action, and check the toast and the files.
- [ ] **Step 4: Commit** with the message "Quick find actions".

### Task 8: Docs, welcome note, checks and PR

- [ ] **Step 1: Update the docs.**
  - **`welcome.md`:** mention new notes, Read/Edit, checklists, links, pins, today's note and Recently
    deleted.
  - **`docs/ui.md`:** link to `docs/notes.md`.
  - **README:** add the notes features, the keys and `notepad export`.
- [ ] **Step 2: Screenshots.** Take new README screenshots: Notes with Read mode and a checklist.
- [ ] **Step 3: Run the checks**: fmt, clippy and test, plus a dark-mode and 900 px pass over the new
  surfaces.
- [ ] **Step 4: Final review, then push and open PR #3.**
