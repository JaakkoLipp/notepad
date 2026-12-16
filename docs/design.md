# Notepad: design

## Why

One calm place to dump ideas and tasks without deciding where they go. The AI, run through your
own Claude Code or Codex subscription, files each item, gives it a date when one is implied, and
connects it to Google Calendar, Gmail and Drive. For personal desktop use, it replaces Notion,
Google Keep, Google Calendar and Apple Notes. Capture mostly happens at this PC.

## The product

**Capture.** A single line at the top of the window: "Dump anything…". It is focused when the app
opens and one keystroke away afterwards (`Ctrl/Cmd+N`). Enter saves the text to the Inbox and
clears the line. Nothing else is asked.

**Filing.** A few seconds after the last capture, the app runs one background "file the inbox"
prompt through the CLI. The model turns each Inbox item into a task, note or event, gives it a
short title and an area (Home, Work, a project it noticed), and sets a due date or time when the
text implies one. With Google tools available, it also puts timed items on Google Calendar and
turns "email X" into a Gmail draft. It never sends email and never deletes anything.

**Views (left sidebar, hideable).**
- **Today**: open tasks due today or earlier, and today's events, ordered by time.
- **Upcoming**: the next 14 days as an agenda, grouped by day. This is the calendar.
- **Inbox**: captures not filed yet.
- **Notes**: notes, grouped by area, like Keep and Apple Notes.
- **Tasks**: open tasks, grouped by area.
- **Areas**: one entry per area, showing that area's notes and tasks.
- **Jobs**: scheduled prompts, with the last run of each and a Run button.

**Editing.** Click an item to open it in a pane beside the list. It has the title, the body as
plain markdown, the area and the due date. Changes save as you type. Tasks have a checkbox in the
list.

**Right columns (hidden by default, toggled).**
- **Agent** (`Ctrl/Cmd+J`): chat with Claude Code or Codex. Replies appear as they arrive, and
  each tool call shows as one quiet line ("add_item", "web search"). The conversation continues
  until you start a new one.
- **Brief** (`Ctrl/Cmd+B`): this morning's news brief. It has about 8 stories with one or two
  lines each and a link, picked for you from RSS feeds by a scheduled job.

**Scheduled jobs.** A job is a schedule (5-field cron) plus a prompt, run through the CLI. Jobs
run while the app is open, and a run missed while the app was closed runs once when it next
starts. You create jobs by asking the agent ("every Sunday at 18:00, review my week"). The first
start seeds one job, the 06:30 morning brief.

**MCP.** `notepad mcp` is a stdio MCP server over the same notebook. The app hands it to the CLI on
every run, and you can add it to Claude Code or Codex in your terminal as well.

**Google.** The app has no Google code. Gmail, Calendar and Drive come from MCP servers that
the CLI is connected to: in Claude Code, your claude.ai connectors; in Codex, Google's MCP servers
added with `codex mcp add`. Which tools a background run may use is listed in the config file.

**Keep.** Keep has no API for personal accounts. `notepad import-keep <Takeout/Keep folder>`
imports a Google Takeout export once. Re-running it does not duplicate notes.

**Look and feel.** Warm paper tones, one accent colour, generous spacing, no badges, no red
counters, no animations, no pop-ups. Empty views say something kind and short. The app follows
the OS light or dark setting.

| Token | Light | Dark |
| --- | --- | --- |
| background | `#F7F2EA` | `#1E1A17` |
| panel (sidebar, columns) | `#EFE8DC` | `#26211D` |
| border | `#E2D8C8` | `#3A332D` |
| text | `#3A322B` | `#EDE6DC` |
| muted text | `#8C8073` | `#A39787` |
| accent (terracotta) | `#C46A3C` | `#D98452` |
| done (sage) | `#7C9A6E` | `#8FAF80` |

Body text is 14 px, secondary text 12 px. Spacing comes in 4 px steps, with 16 px around content,
and corners are 8 px.

**Later, beyond v1:**
- A week-grid calendar.
- A global capture hotkey outside the app.
- Capture from the phone, as a job that pulls self-addressed Gmail messages into the Inbox
  (a prompt only).
- Images and attachments.
- Full-text search with FTS5.
- Sync between machines.
- A weekly review view.
- Plugin columns beyond Agent and Brief.
- Notifications for timed tasks.

## v1 scope

Everything under "The product", except the Upcoming view's week grid, which is not planned. The
v1 notebook search is a plain substring search, available to the agent through MCP. The UI has
no search box yet.

## Non-goals

- A Notion-style block editor, databases, nested pages or real-time collaboration.
- A mobile app.
- Sync between machines.
- Any AI client of our own (an LLM API, an MCP client, Google OAuth). The CLIs do all of this.

## Anti-goals

The build fails, even if it works, if any of these happen:
- Capture asks a question before it saves.
- The AI sends, deletes or overwrites anything without being asked to.
- The default screen is busy, or anything nags: badges, overdue reds, notifications.
- The code is hard to read: frameworks the app does not need, layers that wrap one call,
  speculative options.

## Constraints

- Rust (edition 2024) and gpui 0.3 through `gpui-kit` 1.0, which pins gpui and bundles its
  styled components (text inputs, scroll areas, markdown view, themes).
- Linux first. A macOS build runs in CI.
- AI only through the `claude` or `codex` CLI, on your subscription.
- Tests cover only the core: the store, job schedules and parsing CLI output.

## Approaches

How the notebook is stored and how the CLI reaches it:

1. **SQLite file plus a `notepad mcp` stdio command (chosen).** The CLI starts `notepad mcp`,
   which writes the same SQLite file (WAL mode) as the window. The window reloads when SQLite's
   `data_version` changes, which it checks once a second. No network port is opened, and the
   notebook can be reached even with the app closed.
2. **SQLite, with the window serving MCP over localhost HTTP.** Changes show instantly, but it
   means an HTTP server and a tokio runtime inside the UI, plus a port that needs a token. The
   notebook is unreachable while the app is closed.
3. **A folder of markdown files with front matter.** The notes can be read, grepped and kept in
   git, but every view has to scan files, and it needs front-matter parsing and folder watching.
   Its main benefit, syncing between machines, is not needed.

You handed this choice to me. Option 1 is the least code, opens no port and works with the app
closed.

## Architecture

One binary, `notepad`:
- `notepad` opens the window.
- `notepad mcp` serves MCP on stdio.
- `notepad import-keep <dir>` imports a Keep Takeout export.

```
src/
  main.rs       argument dispatch
  config.rs     config.toml: CLI choice, about-me, feeds, tool lists; written with defaults on first run
  store.rs      SQLite: items and jobs; the only code that writes SQL
  mcp.rs        MCP tools over Store, plus RSS gathering for the brief
  agent.rs      builds the claude/codex command line, parses their JSONL output into events
  jobs.rs       cron: which jobs are due
  keep.rs       Takeout import
  ui/
    mod.rs      root view: capture line, sidebar, list, editor, right columns, keybindings, timers
    theme.rs    the palette above applied to the component theme
    chat.rs     Agent column
    editor.rs   item editor pane
```

**Data.** SQLite at `<data dir>/notepad/notepad.db` (`~/.local/share` on Linux,
`~/Library/Application Support` on macOS).

```sql
items(id, kind, title, body, area, due, done, ext, created, updated)
  -- kind: inbox | task | note | event | brief
  -- due:  'YYYY-MM-DD' or 'YYYY-MM-DDTHH:MM' (local time), or NULL
  -- ext:  unique id or URL of what the item mirrors (a calendar event, a Keep note, an email);
  --       adding an item whose ext already exists updates it, so imports are idempotent
jobs(id, name, schedule, prompt, last_run, last_status, created)
```

**MCP tools.**
- `list_items(view, area?)`, where view is one of inbox, today, upcoming, tasks, notes or brief.
- `search(query)`
- `list_areas()`
- `add_item(kind, title, body?, area?, due?, ext?)`
- `update_item(id, ...)`
- `list_jobs()`, `add_job(name, schedule, prompt)`, `remove_job(id)`
- `news_candidates()`: recent headlines from the configured feeds.

There are no delete tools.

**Agent runs.** The prompt goes to stdin and the working directory is the data directory.

```
claude -p --output-format stream-json --verbose --include-partial-messages \
  --mcp-config '{"mcpServers":{"notepad":{"command":"<exe>","args":["mcp"]}}}' \
  --allowedTools <config.allowed_tools> --disallowedTools <config.disallowed_tools> \
  [--resume <session>]
codex --search -a never -s read-only exec --json --skip-git-repo-check \
  -c mcp_servers.notepad.command="<exe>" -c mcp_servers.notepad.args=["mcp"] \
  -c mcp_servers.notepad.default_tools_approval_mode="approve" [resume <thread>] -
```

Both output streams are parsed into events:
- `Session(id)`: the session or thread id, used to resume.
- `Text(delta)`: reply text.
- `Tool(name)`: a tool call.
- `Done(Result<(), String>)`: the run ended.

The default allowed tools are `mcp__notepad`, `WebSearch`, `WebFetch` and the claude.ai Gmail,
Google Calendar and Google Drive connectors. Gmail's send and trash tools are disallowed. Codex is
sandboxed read-only, so it can neither run commands that change anything nor edit files.

**Context.** Each background prompt, and the first message of each chat, starts with a short
header:
- today's date and time, and the timezone;
- `about` from the config;
- the house rules: never send email, never delete, keep titles short, reuse existing areas.

**Change detection.** The window keeps its own connection and polls `PRAGMA data_version` every
second. When it changes, the current view is reloaded.

**Jobs.** Every 30 seconds the window checks each job: it is due if its next fire time after
`last_run` (or `created`) has passed. A due job runs once, even if several fire times were missed.
Each run records its time and its status ("ok" or the error). Only one run of a job is in flight
at a time.

**Brief.** The seeded 06:30 job asks the model to call `news_candidates`, pick about 8 stories
for the reader described in `about`, and save them with `add_item(kind="brief", ...)`. The Brief
column shows the newest brief rendered as markdown. `news_candidates` fetches the configured feeds
concurrently and returns entries from the last 24 hours (outlet, title, link, time and a short
summary), newest first, at most 150. The default feeds are a dozen of Daily's.

## Testing

Unit tests cover only:
- `store`: upsert by `ext`, the Today/Upcoming/Inbox queries and update;
- `jobs`: due-ness, including a missed run;
- `agent`: parsing recorded Claude and Codex output lines.

The UI is checked by hand, and under Xvfb by driving it with `gpui-kit`'s debug driver and capturing the screen.

## Builds

GitHub Actions runs `cargo test` and a release build on Ubuntu and macOS, and uploads both
binaries as artifacts.
