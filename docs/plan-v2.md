# Notepad v2 (UI polish) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rebuild the look and feel of every screen along `docs/ui.md`: the title bar, the three panes,
Notion-style pages, Discord-style chat, quick find and undo. The data model does not change.

**Architecture:** `ui/mod.rs` keeps the app setup, the `Workspace` state and the shell render. Each surface
moves to its own file:
- `sidebar.rs`, `page.rs` (header, capture card, rows, note cards), `jobs.rs`, `brief.rs`;
- `editor.rs`, `chat.rs`, `quick_find.rs`.

These files add `impl Workspace` blocks or their own views. `style.rs` holds the theme, the tags and the
small shared builders. The store gains `count` and `restore`, and `jobs` gains `describe`.

**Tech Stack:** gpui-kit 1: `TitleBar`, `Command`, `Dialog`, dropdown menus, notifications, `Tag`, `Kbd`,
`Spinner`, and Lucide icons through `AllAssets`. rusqlite and croner, as in v1.

**Spec:** `docs/ui.md` (and `docs/design.md` for everything else)

## Global Constraints

- No new crates. Icons come from `gpui_kit::assets::AllAssets` and `gpui_kit::assets::IconName`.
- The colours are exactly those in the `docs/ui.md` token table. Area tags use eight hues, the hue picked
  by hashing the name. Nothing is ever red: overdue and failure use the accent.
- Copy, verbatim:
  - capture: "Take a note, a task, an idea…", then "Saved to Inbox";
  - quick find: "Search or jump to…";
  - chat: "Message Claude…" (or "Message Codex…") and "Claude is thinking…";
  - brief: "No brief yet" and "Write one now";
  - welcome: "Welcome to Notepad";
  - the empty-state lines from Task 4.
- Sizes: the sidebar is 240 px. The page column is at most 760 px, and 380 px while an item is open. The
  side columns are 380 px. Notes cards are 220 px.
- Keys: Ctrl/Cmd plus K, N, J, B or \\, and Esc, as in the `docs/ui.md` keyboard table.
- Tests cover only `store`, `jobs` and `agent`. The UI is verified under Xvfb with the gpui-kit driver and
  `import -window root` screenshots, the helper being `scratchpad/drive.sh`.
- `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` stay clean. Files stay under about
  300 lines.

## Review Focus

1. **Long text** (a 200-character title, a 40-character area name, a body without line breaks) is cut
   with an ellipsis in rows, cards, tags, sidebar entries and the editor header. Nothing pushes the layout
   wider. Task 4 checks this with a seeded long item.
2. **A narrow window** (900×640) with the sidebar, an open item and the Agent column: no pane collapses to
   zero or overlaps, the list keeps 280 px or more, and the editor takes what is left. Task 9 checks this
   with `resize 900x640`.
3. **Dark mode:** every new surface stays readable. Task 9 checks this with the driver's
   `appearance dark`.
4. **Undo after the deleted item's id has been reused:** Undo restores the deleted item and never
   overwrites a newer one. Covered by `store::tests::restore_keeps_newer_items`.
5. **Many areas (30):** the sidebar middle scrolls, and Jobs and the activity panel stay pinned at the
   bottom. Task 3 checks this with 30 seeded areas.

---

### Task 1: Store, jobs and config helpers for the UI

**Files:**
- Modify: `src/store.rs`, `src/jobs.rs`, `src/config.rs`

**Interfaces:**
- Produces:
  - `Store::count(&self, view: &View, today: NaiveDate) -> Result<usize>`, using the same filter as
    `list`.
  - `Store::restore(&self, item: &Item) -> Result<i64>`: inserts a new row with the item's kind, title,
    body, area, due, done, ext and created time, and returns the new id.
  - `#[derive(Hash, Eq)]` on `View`.
  - `jobs::describe(schedule: &str) -> String`: croner's description without the trailing period, or the
    schedule itself when it is invalid.
  - `Cli::name(self) -> &'static str`: "Claude" or "Codex".

- [ ] **Step 1: Write the failing tests:**

```rust
// store.rs
#[test] fn counts_match_lists() {
    let s = Store::memory().unwrap();
    s.add(&new(Kind::Task, "a", Some("2026-12-15"))).unwrap();
    s.add(&new(Kind::Task, "b", Some("2026-12-14"))).unwrap();
    s.add(&new(Kind::Note, "c", None)).unwrap();
    for v in [View::Today, View::Upcoming, View::Inbox, View::Notes, View::Tasks] {
        assert_eq!(s.count(&v, d("2026-12-15")).unwrap(), s.list(&v, d("2026-12-15")).unwrap().len());
    }
}
#[test] fn restore_keeps_newer_items() {
    let s = Store::memory().unwrap();
    let id = s.add(&NewItem { area: Some("Home".into()), ..new(Kind::Note, "old", None) }).unwrap();
    let item = s.get(id).unwrap();
    s.delete(id).unwrap();
    s.add(&new(Kind::Note, "newer", None)).unwrap();
    let back = s.get(s.restore(&item).unwrap()).unwrap();
    assert_eq!((back.title.as_str(), back.area.as_deref(), back.created.as_str()), ("old", Some("Home"), item.created.as_str()));
    assert_eq!(s.list(&View::Notes, d("2026-12-15")).unwrap().len(), 2);
}
// jobs.rs
#[test] fn describes_schedules() {
    assert_eq!(describe("30 6 * * *"), "At 06:30");
    assert_eq!(describe("nonsense"), "nonsense");
}
```

- [ ] **Step 2: Run `cargo test`.** Expected: compile errors for `count`, `restore` and `describe`.
- [ ] **Step 3: Implement them.** `list` and `count` share one private `fn filter(view, today)` that returns
  the filter, the order and the arguments.
- [ ] **Step 4: Run `cargo test`.** Expected: all pass. That is 17 tests.
- [ ] **Step 5: Commit** with the message "Store count/restore, job descriptions".

### Task 2: Theme, icons, fonts and title bar

**Files:**
- Create: `src/ui/style.rs`
- Modify: `src/ui/theme.json`, `src/ui/mod.rs`

**Interfaces:**
- Produces in `style.rs`:
  - `apply_theme(window, cx)`, which also sets the font family to "Inter" when
    `cx.text_system().all_font_names()` has it.
  - `area_tag(area: &str, cx: &App) -> Tag` and `area_color(area: &str, cx: &App) -> Hsla`.
  - `heading(text, cx) -> Div`.
  - `empty_state(icon: IconName, title: &str, hint: &str, cx: &App) -> Div`.
  - `icon_button(id, icon: IconName, tooltip: &str) -> Button`: ghost and small.
  - `keys(key: &str) -> String`: "Ctrl N", or "⌘N" on macOS.
- Produces in `mod.rs`:
  - the `QuickFind` action, bound to Ctrl/Cmd+K and wired in Task 8;
  - the window opens with `TitleBar::window_options()`, at 1200×760;
  - `with_assets(AllAssets)`.

- [ ] **Step 1: Update `theme.json`** to the `docs/ui.md` token table, adding `hover`, `card` (popover),
  `link` (accent text) and `success` (sage).
- [ ] **Step 2: Write `style.rs`.** It takes over `apply_theme` and `shortcut` from `mod.rs`. The tag
  palette is two `[(bg, fg); 8]` arrays (light and dark) from `docs/ui.md`.
- [ ] **Step 3: Build the title bar**, replacing the v1 top bar:
  - the sidebar toggle (`PanelLeft`);
  - the quick-find pill: `Search` icon, "Search or jump to…" and `keys("K")`, 360 px wide and centered;
  - the Brief (`Newspaper`) and Agent (`Sparkles`) toggles, showing as selected when their column is
    open.

  The capture input moves into the page in Task 4. Until then it stays where it is, below the title bar.
- [ ] **Step 4: Verify** with `drive.sh shell 6`. Expected: the title bar shows its three groups, the
  warm palette and Inter.
- [ ] **Step 5: Commit** with the message "Theme tokens, icons, Inter, title bar".

### Task 3: Sidebar

**Files:**
- Create: `src/ui/sidebar.rs`
- Modify: `src/ui/mod.rs`

**Interfaces:**
- Consumes: `Store::count`, `area_color` and `heading`.
- Produces:
  - `Workspace.counts: HashMap<View, usize>`, filled in `reload`;
  - `fn sidebar(&self, cx) -> Div`, which replaces the v1 one;
  - `fn activity(&self, cx) -> Option<Div>`, which takes over from the v1 status text.

- [ ] **Step 1: Build the sidebar.**
  - **Rows:** 32 px high, each with an icon, a label and a count. The icons are Today `Sun`, Upcoming
    `CalendarDays`, Inbox `Inbox`, Notes `StickyNote` and Tasks `CircleCheck`.
  - **Areas:** an 8 px dot in `area_color` in place of an icon.
  - **Scrolling:** the middle part scrolls; Jobs (`Clock`) and the activity panel are pinned to the
    bottom.
- [ ] **Step 2: Build the activity panel.**
  - While busy it shows a `Spinner` and the busy labels as sentences: "Filing your inbox…", or "Running
    ‘Morning brief’…".
  - After a failure it shows `CircleAlert` in the accent colour, the message, and an `X` button that
    clears `error`.
  - Otherwise it is hidden.
- [ ] **Step 3: Verify.** Seed 30 areas, then take a screenshot. Run a fake-claude capture and take a
  screenshot mid-run. Expected: the counts are right, the middle scrolls, and the panel shows
  "Filing your inbox…".
- [ ] **Step 4: Commit** with the message "Sidebar: icons, counts, areas, activity panel".

### Task 4: Pages: header, capture card, rows, note cards, empty states

**Files:**
- Create: `src/ui/page.rs`
- Modify: `src/ui/mod.rs`

**Interfaces:**
- Consumes: `area_tag`, `empty_state`, `keys` and `heading`.
- Produces:
  - `fn page(&self, cx) -> AnyElement`, covering the header, the capture card and the content;
  - `Workspace.saved: Option<Task<()>>`, under which the capture hint reads "Saved to Inbox" for 2 s;
  - `fn page_title(&Page) -> (IconName, String)`, used by the header and by quick find.

- [ ] **Step 1: Build the header and the capture card.**
  - **Header icon:** the page's own icon from the sidebar.
  - **Subtitle:** the date on Today ("Tuesday 15 December"), "Next two weeks" on Upcoming, the count on
    the others.
  - **Capture card:** 12 px corners, the card colour and a faint shadow; a `Plus` icon, a borderless input
    and an `↵` hint.
- [ ] **Step 2: Build the rows.**
  - **Leading mark:** a round 18 px checkbox for tasks; `Clock` for events; a 6 px accent dot for Inbox
    items, which becomes a `Spinner` while `filing`.
  - **Text:** the title and preview, each on one line and truncated.
  - **Right side:** the area tag, then a due chip with a `Calendar` icon. An overdue open task's chip uses
    the accent text colour.
- [ ] **Step 3: Build the Notes grid**: wrapped 220 px cards, each with the title, up to six lines of body
  (`line_clamp(6)`) and a footer with the area tag and the edit date. The open card gets an accent border.
- [ ] **Step 4: Build the layout.** With nothing open the page column is centered at 760 px at most; with
  an item open it is 380 px and the editor takes the rest.
- [ ] **Step 5: Write the empty states**, verbatim:

  | Page | Title | Hint |
  | --- | --- | --- |
  | Today | "Nothing due today" | "Enjoy the calm. {keys(N)} captures anything." |
  | Upcoming | "Nothing in the next two weeks" | "Dated tasks and events show up here." |
  | Inbox | "Inbox zero" | "New captures wait here until the AI files them." |
  | Notes | "No notes yet" | "Ideas and references you capture end up here." |
  | Tasks | "No open tasks" | "Anything to do lands here, grouped by area." |
  | Area | "Nothing open here" | "" |

- [ ] **Step 6: Verify** with screenshots of Today, Upcoming, Inbox, Notes, an empty view, and a seeded
  200-character title. Expected: the layout matches `docs/ui.md` and long text is cut with an ellipsis.
- [ ] **Step 7: Commit** with the message "Pages: header, capture card, rows, note cards, empty states".

### Task 5: Editor as a document

**Files:**
- Modify: `src/ui/editor.rs`, `src/ui/mod.rs`

**Interfaces:**
- Consumes: `Store::restore`.
- Produces: `EditorEvent::{Changed, Closed, Deleted(Item)}`. On `Deleted`, the workspace shows the toast
  "Deleted ‘{title}’" with an Undo action that calls `restore` and reloads.

- [ ] **Step 1: Build the top line**: "Edited {d %b, %H:%M}" in muted text, then a "…" dropdown holding
  Delete (danger, `Trash`) and a close button (`X`).
- [ ] **Step 2: Build the title**: a borderless input at 22 px, semibold.
- [ ] **Step 3: Build the properties**, each a 12 px muted label with an icon:
  - Type (`Shapes`): a dropdown of Task, Note and Event;
  - Area (`Tag`): a borderless input;
  - Due (`Calendar`): a borderless input with the placeholder "Add a date (2026-12-24 18:00)".
- [ ] **Step 4: Build the body**: a borderless textarea with the placeholder "Start writing…".
- [ ] **Step 5: Close on Esc.** The pane handles the propagated `input::Escape` by emitting `Closed`.
- [ ] **Step 6: Verify.** Open an item, change its type, delete it, then click Undo. Expected: the item is
  back, and Esc closes the pane.
- [ ] **Step 7: Commit** with the message "Editor: document layout, type menu, delete with undo".

### Task 6: Agent column

**Files:**
- Modify: `src/ui/chat.rs`

**Interfaces:**
- Consumes: `Cli::name`.
- Produces: `enum Entry { User { text, at }, Assistant { text, at }, Tools(Vec<String>), Error(String) }`.
  Consecutive tool events append to the last `Tools`.

- [ ] **Step 1: Build the header and messages.**
  - **Header:** `Sparkles` and the CLI's name, with a `SquarePen` "New chat" button.
  - **Messages:** a 28 px avatar circle (the user's "Y" on accent soft, or `Sparkles` on the accent), the
    name ("You", or the CLI's name), the time in muted text, and the body below (markdown for the
    assistant).
  - **Tool line:** `Wrench`, then "Used a, b" in muted text.
  - **Errors:** `CircleAlert` and the text in the accent colour.
- [ ] **Step 2: Build the thinking line**: three dots pulsing via `with_animation`, then "{Name} is
  thinking…".
- [ ] **Step 3: Build the empty state**: `Sparkles`, "Ask {Name} about your notes", and four chips:
  "What's on today?", "Plan my week", "Tidy up my inbox", "What did I capture this week?". Clicking a chip
  sends it.
- [ ] **Step 4: Build the composer**: a pill-shaped borderless input with the placeholder "Message
  {Name}…" and an `ArrowUp` send button.
- [ ] **Step 5: Verify** with fake claude: an empty-state screenshot, then a chip click, then the reply.
  Expected: it matches `docs/ui.md`.
- [ ] **Step 6: Commit** with the message "Agent column: messages, thinking dots, suggestions, composer".

### Task 7: Brief column and Jobs page

**Files:**
- Create: `src/ui/brief.rs`, `src/ui/jobs.rs`
- Modify: `src/ui/mod.rs`

**Interfaces:**
- Consumes: `jobs::describe`, `empty_state` and `icon_button`.
- Produces: `fn brief_column(&self, cx) -> Div`, `fn write_brief(&mut self, cx)` (runs `BRIEF_PROMPT` in
  the background, labelled "Writing the brief") and `fn jobs_page(&self, cx) -> Div`.

- [ ] **Step 1: Build the Brief column.**
  - **Masthead:** `Newspaper` and "Morning Brief", with the brief's date in muted text.
  - **Body:** the markdown.
  - **Empty state:** "No brief yet" / "It arrives at 06:30.", with a primary "Write one now" button.
- [ ] **Step 2: Build the Jobs page.** Each job is a card with:
  - its name;
  - `describe(schedule)`;
  - a status line: a dot, sage when ok and accent on a failure, then "ok · {last run}" or the error;
  - a `Play` "Run now" button;
  - a "…" menu holding Remove.

  Its empty state is "No scheduled jobs" / "Ask the agent: \"every Sunday at 18:00, review my week\"".
- [ ] **Step 3: Verify** with screenshots of the brief empty state, the brief after "Write one now"
  (fake claude), and the Jobs page.
- [ ] **Step 4: Commit** with the message "Brief column and Jobs page".

### Task 8: Quick find

**Files:**
- Create: `src/ui/quick_find.rs`
- Modify: `src/ui/mod.rs`

**Interfaces:**
- Consumes: `Store::search`, `page_title` and `Page`.
- Produces: `QuickFind::new(store: Rc<Store>, pages: Vec<Page>, window, cx)` and
  `QuickFindEvent::{Go(Page), Open(i64)}`. Workspace's `quick_find(window, cx)` opens the dialog (560 px
  wide), subscribes to it and closes the dialog on either event.

- [ ] **Step 1: Build the palette.**
  - **Groups:** "Go to", holding the views, the areas and Jobs; then "Items", up to 20 results of
    `store.search(query)`, refreshed by `on_query`, each with an icon for its kind.
  - **Search field:** the placeholder "Search or jump to…".
  - **Empty state:** "No matches".
- [ ] **Step 2: Handle the result.** `Open(id)` goes to the item's home view and opens it: Inbox for inbox
  items, Tasks, Notes, Upcoming for events, or the Brief column for briefs.
- [ ] **Step 3: Verify.** Press Ctrl+K, type part of a body word, press Enter. Expected: the item opens in
  its view. Also check that Esc closes the palette.
- [ ] **Step 4: Commit** with the message "Quick find".

### Task 9: Welcome note, docs, checks and PR

**Files:**
- Create: `src/ui/welcome.md`
- Modify: `src/ui/mod.rs`, `README.md`, `docs/design.md`, `docs/screenshot.png`

- [ ] **Step 1: Seed the welcome note.** `take_fresh` adds the note "Welcome to Notepad", with
  `welcome.md` (about 25 lines: capture, views, columns, jobs, MCP, keys) as its body.
- [ ] **Step 2: Run the Review Focus checks**: `appearance dark` screenshots of every surface, and
  `resize 900x640` with the editor and Agent open. Expected: everything readable, and no collapsed or
  overlapping panes.
- [ ] **Step 3: Update the docs.**
  - **Screenshots:** take new ones for the README; one should show light mode with the editor and Agent
    open.
  - **`docs/design.md`:** its "Look and feel" section points to `docs/ui.md`.
  - **README:** says to install Inter for the intended look on Linux.
- [ ] **Step 4: Run the checks.** Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`
  and `cargo test`. Expected: all clean.
- [ ] **Step 5: Final review, then push and open a draft PR #2.**
