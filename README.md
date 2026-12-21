# Notepad

A journal that sorts itself. Write down whatever is on your mind; your own Claude Code or Codex subscription
turns it into tasks, events and notes, puts them on your calendar and writes you a morning brief. Rust and
[gpui](https://gpui.rs), for macOS and Linux.

![The Journal: what you wrote, and what it became](docs/screenshot.png)
![A task open beside the Journal, with the words it came from, in dark mode](docs/screenshot-dark.png)

- **Journal.** The app opens on a page to write in, with the cursor ready. Write several things at once if you
  like and press ⌘↩ (Ctrl+Enter). Your words stay as you wrote them, and a few seconds later the tasks, events
  and notes they became appear underneath, each with an area and a date when one is implied. From any other page,
  ⌘N opens the same writing area without leaving your place. Unsorted text is kept as a draft.
- **Pages.** Today, Upcoming (two weeks), Tasks, Notes (as cards), and one page per area. Click an item to open it
  beside the list; Esc closes it. An item that came from the Journal shows the words it came from.
- **Notes.** ⇧⌘N starts one. Notes are Markdown: they open in Read, with checklists you can tick, and switch to
  Edit with ⌘E, a double-click or the Edit button. `[[Title]]` links to another note (creating it if needed), and
  each note lists the notes that link to it. Pin notes to keep them first, filter them, and group them by area or
  by date. Today's Note, in the File menu and quick find, is one longer page a day.
- **AI on a note.** The ✦ menu hands the open note to the agent: extract tasks, tidy up, summarize, or suggest a
  title and area. The note updates as the agent works.
- **Quick find** (⌘K). Jump to any page, area or item. It also finds items by the words you first wrote.
- **Agent** (⌘J). Chat with Claude Code or Codex about your notebook, the web and your Google apps.
- **Brief** (⌘B). This morning's news, picked from your feeds at 06:30, or now with one click.
- **Jobs.** Scheduled prompts. Ask the agent "every Sunday at 18:00, review my week" and it schedules one.
- **Recently Deleted.** Deleted items wait there for 30 days, with Restore.
- **Export.** `notepad export <folder>`, or Export Notes as Markdown in quick find (to `~/Documents/Notepad`),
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
   adjust `feeds`. ⌘, (Ctrl+,) opens it from the app.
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
`remove_job`, `news_candidates`. There is no delete. `list_items` with the view `journal` returns what you wrote,
each entry with the items it became.

## Keys

On Linux, use Ctrl where this says ⌘.

| Keys | |
| --- | --- |
| ⌘↩ | sort what you wrote |
| ⌘N | new entry |
| ⇧⌘N | new note |
| ⌘1 to ⌘5 | Journal, Today, Upcoming, Tasks, Notes |
| ⌘K | quick find |
| ⌥↑ / ⌥↓ (Alt on Linux) | previous / next item |
| ⌘J | Agent column |
| ⌘B | Brief column (in a note: bold) |
| ⌘\\ | sidebar |
| ⌘, | settings |
| Esc | close the open item or dialog |

In a note: ⌘E switches between Edit and Read; ⌘B, ⌘I and ⇧⌘L add bold, italic and a checklist item.

## Code

```
src/main.rs      notepad | notepad mcp | notepad import-keep <dir> | notepad export <dir>
src/config.rs    config.toml with commented defaults
src/store.rs     SQLite: items and jobs
src/mcp.rs       MCP tools over the store, RSS for the brief
src/agent.rs     runs claude/codex, parses their JSON streams, the sorting and brief prompts
src/jobs.rs      cron schedules
src/keep.rs      Takeout import
src/markdown.rs  checklists, [[links]], plain-text previews
src/export.rs    notes to Markdown files
src/ui/          mod.rs (window, state), menus, sidebar, composer, journal, page, notes, editor + editor_body,
                 chat, brief, jobs, quick_find, runs, style + theme.json
```

Why it is built this way: [docs/design.md](docs/design.md). The Journal: [docs/journal.md](docs/journal.md). How it
looks: [docs/ui.md](docs/ui.md). Notes: [docs/notes.md](docs/notes.md).
