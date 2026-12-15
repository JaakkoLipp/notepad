# Notepad v1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Linux-first gpui desktop notebook. You dump text into it, and your Claude Code or
Codex CLI files it, schedules it, runs cron prompts and writes a morning brief, all through the
app's own MCP server.

**Architecture:** One binary. `notepad` opens the window, `notepad mcp` serves the SQLite
notebook over stdio MCP, and `notepad import-keep` imports a Takeout export. The window runs the
CLI as a child process and parses its JSONL output, and reloads when SQLite's `data_version`
changes.

**Tech Stack:**
- Rust 2024 on stable ≥ 1.100.
- `gpui-kit` 1 (gpui 0.3 plus gpui-component).
- `rusqlite` (bundled), `rmcp` 3 (server, stdio), `tokio`, `reqwest` (rustls), `feed-rs`,
  `croner`, `chrono`, `serde`, `toml`, `dirs`, `smol` (channels).

**Spec:** `docs/design.md`

## Global Constraints

- Keep the code small, with few comments and no speculative options (YAGNI).
- Tests cover only `store`, `jobs` and `agent` parsing and spawning.
- Timestamps:
  - `due` is local time: `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM`.
  - `created`, `updated` and `last_run` are `YYYY-MM-DDTHH:MM:SS` in local time.
- MCP has no delete tools. Gmail send and trash are in the default `disallowed_tools`.
- The look comes from the design's palette table (light and dark), 14/12 px text, 4 px spacing
  steps and 8 px radius.
- Keybindings: `secondary-n` capture, `secondary-j` Agent, `secondary-b` Brief, `secondary-\`
  sidebar, `escape` closes the editor.
- Data lives at `dirs::data_dir()/notepad/notepad.db` and config at
  `dirs::config_dir()/notepad/config.toml`.

## Review Focus

1. **CLI missing or not logged in.** The Agent column and filing show the error text; nothing
   hangs or crashes. Covered by `agent::tests::missing_binary_reports_error`.
2. **Unknown or non-JSON lines from the CLI** (warnings, new event types) are ignored. Covered
   by `agent::tests::ignores_noise`.
3. **The AI writes a malformed `due`** ("tomorrow", `2026-12-16 10:00`). The store normalizes a
   space to `T` and rejects anything else, and the MCP error lets the model retry. Covered by
   `store::tests::due_is_validated`.
4. **An invalid cron expression from `add_job`** is rejected, and nothing is stored. Covered by
   `jobs::tests::invalid_schedule_errors`; `add_job` calls `jobs::next_after` before inserting.
5. **The window and `notepad mcp` write at the same time.** WAL mode and a 5 s busy timeout mean
   neither write fails. Covered by `store::tests::two_connections_write`.

---

### Task 1: Scaffold, config and store

**Files:**
- Create: `Cargo.toml`, `src/main.rs`, `src/config.rs`, `src/store.rs`

**Interfaces:**
- Produces in `store.rs`:
  - `enum Kind { Inbox, Task, Note, Event, Brief }`: serde lowercase, JsonSchema,
    ToSql/FromSql as lowercase text.
  - `struct Item { id: i64, kind: Kind, title: String, body: String, area: Option<String>,
    due: Option<String>, done: bool, ext: Option<String>, created: String, updated: String }`
    (Serialize).
  - `struct NewItem { kind: Kind, title: String, body: Option<String>, area: Option<String>,
    due: Option<String>, ext: Option<String> }` (Deserialize and JsonSchema, reused by MCP).
  - `struct Patch { kind, title, body, area, due: Option<..>, done: Option<bool> }`
    (Deserialize, JsonSchema, Default). An empty string clears `area` or `due`.
  - `enum View { Inbox, Today, Upcoming, Tasks, Notes, Brief, Area(String) }`
  - `struct Job { id: i64, name: String, schedule: String, prompt: String,
    last_run: Option<String>, last_status: Option<String>, created: String }`
  - `Store::open(&Path) -> Result<Store>`, which sets WAL and busy_timeout 5000 and creates the
    schema if missing.
  - `Store::memory() -> Result<Store>`
  - `list(&self, &View, today: NaiveDate) -> Result<Vec<Item>>`, `get(i64) -> Result<Item>`
  - `add(&NewItem) -> Result<i64>`, which upserts when `ext` matches.
  - `update(i64, &Patch) -> Result<Item>`, `delete(i64) -> Result<()>`
  - `search(&str) -> Result<Vec<Item>>`, `areas() -> Result<Vec<String>>`,
    `data_version() -> Result<i64>`
  - `jobs() -> Result<Vec<Job>>`, `add_job(name, schedule, prompt) -> Result<i64>`,
    `remove_job(i64) -> Result<()>`, `record_run(i64, at: &str, status: &str) -> Result<()>`
- Produces in `config.rs`:
  - `enum Cli { Claude, Codex }`
  - `struct Config { cli: Cli, about: String, feeds: Vec<String>, allowed_tools: Vec<String>,
    disallowed_tools: Vec<String> }`
  - `config::load() -> Result<Config>`, which writes the commented `DEFAULT` on first run.
  - `config::db_path() -> PathBuf`

- [ ] **Step 1: Write the failing tests** in `src/store.rs` (`#[cfg(test)] mod tests`):

```rust
fn d(s: &str) -> NaiveDate { s.parse().unwrap() }
fn new(kind: Kind, title: &str, due: Option<&str>) -> NewItem { /* fields, rest None */ }

#[test] fn ext_upserts() {
    let s = Store::memory().unwrap();
    let a = s.add(&NewItem { ext: Some("cal:1".into()), ..new(Kind::Event, "Dentist", Some("2026-12-15T09:00")) }).unwrap();
    let b = s.add(&NewItem { ext: Some("cal:1".into()), ..new(Kind::Event, "Dentist moved", Some("2026-12-15T10:00")) }).unwrap();
    assert_eq!(a, b);
    assert_eq!(s.get(a).unwrap().title, "Dentist moved");
}
#[test] fn views() {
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
#[test] fn done_tasks_leave_today() {
    let s = Store::memory().unwrap();
    let id = s.add(&new(Kind::Task, "t", Some("2026-12-15"))).unwrap();
    s.update(id, &Patch { done: Some(true), ..Default::default() }).unwrap();
    assert!(s.list(&View::Today, d("2026-12-15")).unwrap().is_empty());
}
#[test] fn due_is_validated() {
    let s = Store::memory().unwrap();
    let id = s.add(&new(Kind::Task, "t", None)).unwrap();
    assert!(s.update(id, &Patch { due: Some("tomorrow".into()), ..Default::default() }).is_err());
    let i = s.update(id, &Patch { due: Some("2026-12-16 10:00".into()), ..Default::default() }).unwrap();
    assert_eq!(i.due.as_deref(), Some("2026-12-16T10:00"));
    let i = s.update(id, &Patch { due: Some("".into()), ..Default::default() }).unwrap();
    assert_eq!(i.due, None);
}
#[test] fn two_connections_write() {
    let path = std::env::temp_dir().join(format!("notepad-test-{}.db", std::process::id()));
    let (a, b) = (Store::open(&path).unwrap(), Store::open(&path).unwrap());
    let v = a.data_version().unwrap();
    b.add(&new(Kind::Inbox, "from mcp", None)).unwrap();
    a.add(&new(Kind::Inbox, "from ui", None)).unwrap();
    assert_ne!(a.data_version().unwrap(), v);
    assert_eq!(a.list(&View::Inbox, d("2026-12-15")).unwrap().len(), 2);
    let _ = std::fs::remove_file(&path);
}
```

- [ ] **Step 2: Run `cargo test store`.** Expected: compile failure, because nothing exists yet.
- [ ] **Step 3: Implement the store, config and a `main.rs`** that dispatches `mcp`, `import-keep`
  and the default UI. Unbuilt arms call `todo!()` until their task.
  - Queries (all use `today`):
    - Today: tasks not done with `substr(due,1,10) <= today`, plus events with
      `substr(due,1,10) = today`.
    - Upcoming: tasks and events not done with `due` in `[today, today+14]`.
    - Tasks: open tasks ordered by area, then due (nulls last).
    - Notes: ordered by area, then `updated` descending.
    - Brief: newest first.
    - Area: not done, kinds task, note and event.
  - `due` validation: accept `%Y-%m-%d` or `%Y-%m-%dT%H:%M` after replacing one space with `T`.
- [ ] **Step 4: Run `cargo test store`.** Expected: 5 passed.
- [ ] **Step 5: Commit** with the message "store, config and scaffold".

### Task 2: Jobs

**Files:**
- Create: `src/jobs.rs`

**Interfaces:**
- Produces:
  - `jobs::next_after(schedule: &str, after: NaiveDateTime) -> Result<NaiveDateTime>`: a
    5-field cron in local time, using `croner`.
  - `jobs::is_due(job: &Job, now: NaiveDateTime) -> bool`: true when
    `next_after(last_run.or(created)) <= now`. It is false for an invalid schedule.

- [ ] **Step 1: Write the failing tests:**

```rust
fn t(s: &str) -> NaiveDateTime { s.parse().unwrap() }
fn job(schedule: &str, last: Option<&str>) -> Job { /* created "2026-12-01T00:00:00" */ }
#[test] fn due_after_fire_time() {
    assert!(!is_due(&job("30 6 * * *", Some("2026-12-15T06:30:00")), t("2026-12-15T12:00:00")));
    assert!(is_due(&job("30 6 * * *", Some("2026-12-14T06:30:00")), t("2026-12-15T06:30:00")));
}
#[test] fn missed_runs_fire_once() {
    let j = job("30 6 * * *", Some("2026-12-10T06:30:00"));
    assert!(is_due(&j, t("2026-12-15T08:00:00")));
    assert!(!is_due(&job("30 6 * * *", Some("2026-12-15T08:00:00")), t("2026-12-15T09:00:00")));
}
#[test] fn invalid_schedule_errors() {
    assert!(next_after("every morning", t("2026-12-15T00:00:00")).is_err());
    assert!(!is_due(&job("every morning", None), t("2026-12-15T00:00:00")));
}
```

- [ ] **Step 2: Run `cargo test jobs`.** Expected: compile failure.
- [ ] **Step 3: Implement both functions in `src/jobs.rs`.**
- [ ] **Step 4: Run `cargo test jobs`.** Expected: 3 passed.
- [ ] **Step 5: Commit** with the message "cron jobs".

### Task 3: Agent runner

**Files:**
- Create: `src/agent.rs`

**Interfaces:**
- Consumes: `Config`, `Cli`.
- Produces:
  - `enum Event { Session(String), Text(String), Tool(String), Done(Result<(), String>) }`
  - `agent::parse(cli: Cli, line: &str) -> Vec<Event>`
  - `agent::command(cfg: &Config, session: Option<&str>) -> std::process::Command`: the exact
    command lines from the design. The working directory is the db's directory, and the prompt
    goes to stdin.
  - `agent::spawn(cmd: Command, cli: Cli, prompt: String) -> smol::channel::Receiver<Event>`:
    a std thread writes the prompt, closes stdin and streams parsed events. It always ends with
    exactly one `Done`. A spawn failure, or a non-zero exit without a `Done`, becomes `Err` with
    the last stderr line.
  - `agent::start(cfg: &Config, prompt: &str, session: Option<&str>) -> Receiver<Event>`
  - `agent::header(cfg: &Config) -> String`: the date and time, timezone, `about`, and the
    house rules.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn claude_stream() {
    let ev = |l| parse(Cli::Claude, l);
    assert_eq!(ev(r#"{"type":"system","subtype":"init","session_id":"s1"}"#), [Event::Session("s1".into())]);
    assert_eq!(ev(r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}}"#), [Event::Text("Hi".into())]);
    assert_eq!(ev(r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Hi"},{"type":"tool_use","name":"mcp__notepad__add_item","input":{}}]}}"#), [Event::Tool("add_item".into())]);
    assert_eq!(ev(r#"{"type":"result","subtype":"success","is_error":false,"result":"ok"}"#), [Event::Done(Ok(()))]);
    assert_eq!(ev(r#"{"type":"result","subtype":"error_during_execution","is_error":true,"result":"boom"}"#), [Event::Done(Err("boom".into()))]);
}
#[test] fn codex_stream() {
    let ev = |l| parse(Cli::Codex, l);
    assert_eq!(ev(r#"{"type":"thread.started","thread_id":"t1"}"#), [Event::Session("t1".into())]);
    assert_eq!(ev(r#"{"type":"item.started","item":{"id":"i","type":"mcp_tool_call","server":"notepad","tool":"add_item","arguments":{},"result":null,"error":null,"status":"in_progress"}}"#), [Event::Tool("add_item".into())]);
    assert_eq!(ev(r#"{"type":"item.completed","item":{"id":"i","type":"agent_message","text":"Done."}}"#), [Event::Text("Done.".into())]);
    assert_eq!(ev(r#"{"type":"turn.completed","usage":{}}"#), [Event::Done(Ok(()))]);
    assert_eq!(ev(r#"{"type":"turn.failed","error":{"message":"limit"}}"#), [Event::Done(Err("limit".into()))]);
}
#[test] fn ignores_noise() {
    assert!(parse(Cli::Claude, "Warning: something").is_empty());
    assert!(parse(Cli::Codex, r#"{"type":"item.updated","item":{"id":"i","type":"todo_list","items":[]}}"#).is_empty());
}
#[test] fn missing_binary_reports_error() {
    let rx = spawn(Command::new("/nonexistent/claude"), Cli::Claude, "hi".into());
    assert!(matches!(rx.recv_blocking().unwrap(), Event::Done(Err(_))));
}
#[test] fn exit_without_result_reports_error() {
    let mut c = Command::new("sh"); c.args(["-c", "cat >/dev/null; echo oops >&2; exit 3"]);
    assert_eq!(spawn(c, Cli::Claude, "hi".into()).recv_blocking().unwrap(), Event::Done(Err("oops".into())));
}
```

  The tool name is the part after the last `__`, so Claude's `mcp__notepad__add_item` becomes
  `add_item`. Codex `web_search` items become `Tool("web search")`.

- [ ] **Step 2: Run `cargo test agent`.** Expected: compile failure.
- [ ] **Step 3: Implement it in `src/agent.rs`.**
- [ ] **Step 4: Run `cargo test agent`.** Expected: 5 passed.
- [ ] **Step 5: Commit** with the message "run claude/codex and parse their streams".

### Task 4: MCP server and news candidates

**Files:**
- Create: `src/mcp.rs`
- Modify: `src/main.rs` (the `mcp` arm builds a tokio runtime and calls `mcp::serve`)

**Interfaces:**
- Consumes: `Store`, `NewItem`, `Patch`, `View`, `jobs::next_after`, `Config.feeds`.
- Produces: `mcp::serve(store: Store, feeds: Vec<String>) -> anyhow::Result<()>` (async, stdio).
  - Tools return JSON text:
    - `list_items { view: "inbox"|"today"|"upcoming"|"tasks"|"notes"|"brief", area? }`
    - `search { query }`
    - `list_areas {}`
    - `add_item NewItem`
    - `update_item { id, ..Patch }`
    - `list_jobs {}`
    - `add_job { name, schedule, prompt }`
    - `remove_job { id }`
    - `news_candidates {}`
  - Server instructions: one paragraph, giving the `due` format and saying nothing can be deleted.

- [ ] **Step 1: Implement the tools.** Store errors become tool errors whose message the model
  can read. `news_candidates` fetches the feeds concurrently with a 10 s timeout each and skips
  failures. It keeps entries from the last 24 h (`published` or `updated`), newest first, at most
  150, each `{outlet, title, link, time, summary ≤ 300 chars}`.
- [ ] **Step 2: Verify over stdio.** Pipe `initialize`, `notifications/initialized`,
  `tools/list` and `tools/call add_item` JSON-RPC lines into `cargo run -- mcp`.
  Expected: 9 tools listed, and `add_item` returns an id that `sqlite3` then shows in the db.
- [ ] **Step 3: Commit** with the message "MCP server over the notebook".

### Task 5: Window, theme, capture, sidebar and lists

**Files:**
- Create: `src/ui/mod.rs`, `src/ui/theme.rs`
- Modify: `src/main.rs` (the default arm calls `ui::run(cfg)`)

**Interfaces:**
- Consumes: `Store` (shared as `Rc<Store>`), `View`, `Item`, `Config`.
- Produces:
  - `ui::run(cfg: Config)`
  - `Workspace` (root view) with `page: Page` (`enum Page { Items(View), Jobs }`) and
    `reload(&mut self, cx)`.
  - The actions `FocusCapture`, `ToggleSidebar`, `ToggleChat`, `ToggleBrief` and `CloseEditor`.

- [ ] **Step 1: Build the theme** from the palette, following the OS appearance.
- [ ] **Step 2: Build the root layout.**
  - The capture line runs across the top, with a quiet status text on its right.
  - Sidebar entries are Today, Upcoming, Inbox, Notes, Tasks, then one per area, then Jobs.
  - The list groups items by area (Notes, Tasks) or by day (Upcoming). Tasks get a checkbox.
  - Each empty view shows one kind line (for example "Nothing due today.").
- [ ] **Step 3: Capture.** Enter adds `Kind::Inbox` with the text as the title, clears the line,
  reloads and arms filing (Task 7).
- [ ] **Step 4: Reload.** Poll `data_version` every second and reload on change. The app's own
  writes reload directly.
- [ ] **Step 5: Verify.** Run under Xvfb with `GPUI_KIT_DRIVER=stdin`, type into the capture
  line, press Enter, then capture the screen with `import -window root` (gpui 0.3 has no window screenshots on Linux). Expected: the item appears in Inbox, rendered in the
  warm palette.
- [ ] **Step 6: Commit** with the message "window, capture and views".

### Task 6: Editor pane

**Files:**
- Create: `src/ui/editor.rs`

**Interfaces:**
- Consumes: `Rc<Store>`, `Item`, `Patch`.
- Produces: `Editor::new(store, item, window, cx)`, which emits `Changed` when it saves.

- [ ] **Step 1: Build the pane.** It has a title input, a multi-line markdown body, an area
  input, a due input and a delete button. Each field saves its own `Patch` on change; an invalid
  `due` shows its error in muted text and saves nothing. Escape closes the pane.
- [ ] **Step 2: Verify with a screenshot:** click an item, edit its body, then reload.
  Expected: the edit persists.
- [ ] **Step 3: Commit** with the message "item editor".

### Task 7: Agent column, filing and jobs

**Files:**
- Create: `src/ui/chat.rs`
- Modify: `src/ui/mod.rs`

**Interfaces:**
- Consumes: `agent::start`, `agent::header`, `Event`, `jobs::is_due`, `Store::jobs` and
  `Store::record_run`.
- Produces:
  - `Chat` view, with entries `User(String) | Assistant(String) | Tool(String)`, an input, a
    `session: Option<String>` and a New button.
  - `Workspace::run_background(name, prompt, cx)`.

- [ ] **Step 1: Build the chat.**
  - Enter sends. The first message of a session gets `header()` prepended.
  - `Text` appends to the last assistant entry. `Tool` adds a muted line.
  - `Done(Err)` shows the error as a muted line.
  - Input is disabled while a run is in flight.
- [ ] **Step 2: Filing.** Each capture re-arms a 4 s timer. When it fires (or as soon as any
  running filing ends), it runs `FILE_PROMPT` in the background, which keeps only one filing run
  in flight. The status text reads "filing…" while it runs and shows the error if the run fails.
- [ ] **Step 3: Jobs.** Every 30 s, each job for which `is_due` holds (and that is not running)
  runs. On `Done` it records the run with `record_run(now, "ok" | err)`. The Jobs page lists the
  name, schedule, last run and status, with Run and Remove buttons.
- [ ] **Step 4: Seed** the "Morning brief" job (`30 6 * * *`, `BRIEF_PROMPT`) when no jobs exist
  on first start.
- [ ] **Step 5: Verify with a fake `claude`.** Put a script that prints the recorded stream
  first on `PATH`, then:
  - send a chat message and check that the reply and a tool line render;
  - capture an item and check that the filing status appears and clears;
  - click Run on a job and check that the run is recorded.
- [ ] **Step 6: Commit** with the message "agent column, inbox filing, scheduled jobs".

### Task 8: Brief column and Keep import

**Files:**
- Create: `src/keep.rs`
- Modify: `src/ui/mod.rs`, `src/main.rs`

**Interfaces:**
- Produces: `keep::import(store: &Store, dir: &Path) -> Result<usize>`.

- [ ] **Step 1: Build the Brief column.** It renders the newest `Kind::Brief` body as markdown,
  with the date as its heading. With no brief yet, it reads "No brief yet. It arrives at 06:30,
  or ask the agent for one."
- [ ] **Step 2: Build Keep import.**
  - For each `*.json`, skip trashed notes. The body is `textContent`, or the checklist as
    `- [ ]` / `- [x]` lines.
  - The area is the first label. `ext` is `keep:<file stem>`, and the kind is `Note`.
  - The command prints the number of notes imported.
- [ ] **Step 3: Verify.**
  - Import a two-file fixture twice. Expected: 2 notes, not 4.
  - Insert a brief through MCP and take a screenshot. Expected: the column renders it.
- [ ] **Step 4: Commit** with the message "brief column and Keep import".

### Task 9: CI, README and end-to-end check

**Files:**
- Create: `.github/workflows/ci.yml`
- Modify: `README.md`

- [ ] **Step 1: Add CI** with an `ubuntu-latest` / `macos-latest` matrix. It runs
  `cargo test --locked` and `cargo build --release --locked`, then uploads `target/release/notepad`.
  Linux needs the apt packages for xkbcommon, wayland, vulkan and x11-xcb.
- [ ] **Step 2: Write the README.** Cover what it is, building it, the first run, connecting
  Google (claude.ai connectors or `codex mcp add`), using `notepad mcp` from a terminal CLI, the
  keyboard shortcuts and the config file.
- [ ] **Step 3: Run the end-to-end check.**
  - Run `claude -p` with `--mcp-config` pointing at `target/debug/notepad mcp`, asking it to
    add a task. Expected: the task appears in the window.
  - Run `cargo test` and `cargo clippy`. Expected: both clean.
- [ ] **Step 4: Commit and push**, then open a draft PR.
