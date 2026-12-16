# Notepad

A calm place to dump ideas and tasks. Your own Claude Code or Codex subscription files them, puts them on
your calendar and writes you a morning brief. Rust and [gpui](https://gpui.rs), Linux first, macOS too.

![Notes, with a note open in Read](docs/screenshot.png)
![Tidy up from the ✦ menu: the agent rewrites the note as a checklist, in dark mode](docs/screenshot-dark.png)

- **Capture.** Type into "Take a note, a task, an idea…" and press Enter. A few seconds later the AI files it as a
  task, note or event, with a short title, an area and a date when one is implied.
- **Views.** Today, Upcoming (two weeks), Inbox, Notes (as cards), Tasks, and one view per area. Click an item to
  open it beside the list; Esc closes it.
- **Notes.** Ctrl/Cmd+Shift+N starts one. Notes are Markdown: they open in Read, with checklists you can tick,
  and switch to Edit with Ctrl/Cmd+E, a double-click or the formatting bar. `[[Title]]` links to another note
  (creating it if needed), and each note lists the notes that link to it. Pin notes to keep them first, filter
  them, and group them by area or by date. Today's note is one journal page a day.
- **AI on a note.** The ✦ menu hands the open note to the agent: extract tasks, tidy up, summarize, or suggest a
  title and area. The note updates as the agent works.
- **Quick find** (Ctrl/Cmd+K). Jump to any view, area or item.
- **Agent** (Ctrl/Cmd+J). Chat with Claude Code or Codex about your notebook, the web and your Google apps.
- **Brief** (Ctrl/Cmd+B). This morning's news, picked from your feeds at 06:30, or now with one click.
- **Jobs.** Scheduled prompts. Ask the agent "every Sunday at 18:00, review my week" and it schedules one.
- **Recently deleted.** Deleted items wait there for 30 days, with Restore.
- **Export.** `notepad export <folder>`, or "Export notes as Markdown" in quick find (to `~/Documents/Notepad`),
  writes each note to `<area>/<title>.md`.

The AI never sends or deletes: it writes Gmail drafts, has no delete tool, and its tool access is listed in the
config file.

## Build

Rust stable 1.100 or newer. On Linux:

```sh
sudo apt install libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libwayland-dev libvulkan-dev \
  libfontconfig-dev libfreetype-dev
cargo run --release
```

For the intended look on Linux, install the Inter font (`sudo apt install fonts-inter`); without it the
system font is used. On macOS, Xcode is enough. `cargo test` covers the store, the job schedules, the CLI stream parsing, the
Markdown helpers and the export.

## First run

1. Install and log in to [Claude Code](https://code.claude.com) (`claude`) or Codex (`codex`).
2. Start `notepad`. It writes its config to `~/.config/notepad/config.toml` (macOS:
   `~/Library/Application Support/notepad/config.toml`). Pick `cli`, write a few lines `about` yourself and
   adjust `feeds`.
3. The notebook is one SQLite file: `~/.local/share/notepad/notepad.db` (macOS:
   `~/Library/Application Support/notepad/notepad.db`).

## Google: Gmail, Calendar, Drive

The app has no Google code of its own; the CLI brings its MCP connections.

- **Claude Code:** with a claude.ai login, your claude.ai connectors (Gmail, Google Calendar, Google Drive) are
  available to `claude -p`. They are in `allowed_tools`, and sending, replying, forwarding and trashing are in
  `disallowed_tools`. If `claude mcp list` names them differently, adjust both lists.
- **Codex:** add Google's [Workspace MCP servers](https://developers.google.com/workspace/guides/configure-mcp-servers)
  with `codex mcp add`.

**Keep** has no API for personal accounts. `notepad import-keep ~/Downloads/Takeout/Keep` imports a Google
Takeout export once; running it again updates instead of duplicating.

## MCP

`notepad mcp` serves the notebook over stdio, and the app hands it to the CLI on every run. To reach your
notebook from a terminal session as well:

```sh
claude mcp add notepad -- notepad mcp
codex mcp add notepad -- notepad mcp
```

Tools: `list_items`, `get_item`, `search`, `list_areas`, `add_item`, `update_item`, `list_jobs`, `add_job`,
`remove_job`, `news_candidates`. There is no delete.

## Keys

| Keys | |
| --- | --- |
| Ctrl/Cmd+K | quick find |
| Ctrl/Cmd+N | capture |
| Ctrl/Cmd+Shift+N | new note |
| Alt+↑ / Alt+↓ | previous / next item |
| Ctrl/Cmd+J | Agent column |
| Ctrl/Cmd+B | Brief column (in a note: bold) |
| Ctrl/Cmd+\\ | sidebar |
| Esc | close the open item or dialog |

In a note: Ctrl/Cmd+E switches between Edit and Read; Ctrl/Cmd+B, Ctrl/Cmd+I and Ctrl/Cmd+Shift+L add bold,
italic and a checklist item.

## Code

```
src/main.rs      notepad | notepad mcp | notepad import-keep <dir> | notepad export <dir>
src/config.rs    config.toml with commented defaults
src/store.rs     SQLite: items and jobs
src/mcp.rs       MCP tools over the store, RSS for the brief
src/agent.rs     runs claude/codex, parses their JSON streams, the filing and brief prompts
src/jobs.rs      cron schedules
src/keep.rs      Takeout import
src/markdown.rs  checklists, [[links]], plain-text previews
src/export.rs    notes to Markdown files
src/ui/          mod.rs (window, state), sidebar, page, notes, editor + editor_body, chat, brief, jobs,
                 quick_find, style + theme.json
```

Why it is built this way: [docs/design.md](docs/design.md); how it looks: [docs/ui.md](docs/ui.md); notes:
[docs/notes.md](docs/notes.md).
