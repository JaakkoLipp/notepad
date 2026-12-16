# Notepad

A calm place to dump ideas and tasks. Your own Claude Code or Codex subscription files them, puts them on
your calendar and writes you a morning brief. Rust and [gpui](https://gpui.rs), Linux first, macOS too.

![Today with the morning brief](docs/screenshot.png)
![Today with the agent, in dark mode](docs/screenshot-dark.png)

- **Capture.** Type into "Take a note, a task, an idea…" and press Enter. A few seconds later the AI files it as a
  task, note or event, with a short title, an area and a date when one is implied.
- **Views.** Today, Upcoming (two weeks), Inbox, Notes (as cards), Tasks, and one view per area. Click an item to
  open it beside the list; Esc closes it.
- **Quick find** (Ctrl/Cmd+K). Jump to any view, area or item.
- **Agent** (Ctrl/Cmd+J). Chat with Claude Code or Codex about your notebook, the web and your Google apps.
- **Brief** (Ctrl/Cmd+B). This morning's news, picked from your feeds at 06:30, or now with one click.
- **Jobs.** Scheduled prompts. Ask the agent "every Sunday at 18:00, review my week" and it schedules one.

Nothing is sent, deleted or overwritten by the AI: it writes Gmail drafts, never deletes, and its tool access is
listed in the config file.

## Build

Rust stable 1.100 or newer. On Linux:

```sh
sudo apt install libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libwayland-dev libvulkan-dev \
  libfontconfig-dev libfreetype-dev
cargo run --release
```

For the intended look on Linux, install the Inter font (`sudo apt install fonts-inter`); without it the
system font is used. On macOS, Xcode is enough. `cargo test` covers the store, the job schedules and the CLI stream parsing.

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

Tools: `list_items`, `search`, `list_areas`, `add_item`, `update_item`, `list_jobs`, `add_job`, `remove_job`,
`news_candidates`. There is no delete.

## Keys

| Keys | |
| --- | --- |
| Ctrl/Cmd+K | quick find |
| Ctrl/Cmd+N | capture |
| Ctrl/Cmd+J | Agent column |
| Ctrl/Cmd+B | Brief column |
| Ctrl/Cmd+\\ | sidebar |
| Esc | close the open item or dialog |

## Code

```
src/main.rs      notepad | notepad mcp | notepad import-keep <dir>
src/config.rs    config.toml with commented defaults
src/store.rs     SQLite: items and jobs
src/mcp.rs       MCP tools over the store, RSS for the brief
src/agent.rs     runs claude/codex, parses their JSON streams, the filing and brief prompts
src/jobs.rs      cron schedules
src/keep.rs      Takeout import
src/ui/          mod.rs (window, state), sidebar, page, editor, chat, brief, jobs, quick_find, style + theme.json
```

Why it is built this way: [docs/design.md](docs/design.md); how it looks: [docs/ui.md](docs/ui.md).
