# Journal (v4)

## Why

Notepad's promise is "you write, the AI files", but v3 hid the writing. Capture was a one-line field above
whichever list was open, and what you wrote vanished into an inbox, came back reworded and landed somewhere
else. v4 turns it around:
- the app opens on a **Journal**: a place to write, with the cursor already in it;
- **your words stay** where you wrote them, and what the AI made of them is shown underneath;
- one entry can hold **several things**, and the AI takes them apart;
- the window looks and behaves like a **native Mac app**.

## The Journal

```
┌──────────────┬────────────────────────────────────────────────────────┐
│ ● ● ●      ⊟ │                                                  📰  ✦  │
│ ⌕ Search  ⌘K │   Monday, 21 December                                  │
│              │   ╭────────────────────────────────────────────────╮   │
│ ✎ Journal  1 │   │ What's on your mind?                           │   │
│ ☀ Today    4 │   │                                                │   │
│ ▦ Upcoming 6 │   │ Claude sorts it when you're done      Sort ⌘↩  │   │
│ ✓ Tasks    7 │   ╰────────────────────────────────────────────────╯   │
│ ▤ Notes    5 │   Today                                                │
│              │   14:32  dentist tue 9, ask about the crown. and an    │
│ Areas        │          idea: a sourdough newsletter                  │
│ ● Health   1 │          ┌──────────────────────────────────────────┐  │
│ ● Home     3 │          │ ◷ Dentist             ● Health  Tue 09:00│  │
│              │          │ ▤ Sourdough newsletter ● Ideas           │  │
│ 🗑 Deleted    │          └──────────────────────────────────────────┘  │
│ ⏱ Jobs       │   Yesterday                                            │
└──────────────┴────────────────────────────────────────────────────────┘
```

- **Writing.** Return starts a new line, because this is writing. ⌘↩ (Ctrl+Enter on Linux), or the Sort
  button, adds the entry and clears the page for the next one.
- **Nothing typed is lost.** Text you haven't sorted yet is kept as a draft, across pages and restarts.
- **The stream.** Entries run newest first under day headings, each with its time. The words are never
  changed by the AI, and they stay for as long as anything they became does. Only Delete Forever, on the item
  that holds them, removes them sooner.
- **What it became.** Under the words, a grey tile holds one row per task, event or note, with its area and
  date. Tasks can be ticked there; clicking a row opens the item beside the journal.
- **Not sorted yet.** The tile says "Sorting…" while the AI works and "Waiting to be sorted" otherwise. When
  something is waiting, the line under the date says so and offers Sort Now.
- **Quick Entry.** ⌘N on any other page opens the same writing area in a sheet, so you keep your place. On
  the Journal it puts the cursor in the page.
- **Deleting.** Right-click an entry for Delete Entry, which takes what it became along; Undo brings it all back.
- **Older entries.** The latest 100 are shown, with Show Earlier below them.

The Inbox page is gone from the sidebar: an unsorted entry is simply an entry in the Journal. "Today's note",
the long-form page per day, stays in quick find and the File menu.

## The native look

- **Full-height columns.** The sidebar runs to the top of the window with the traffic lights in it. Every
  column has its own 52 px toolbar, as in Mail and Notes, and there is no title bar strip. When Linux asks
  the app to draw its own window buttons, a standard title bar appears above everything.
- **Sidebar.** On macOS it is translucent. Search sits at the top, icons take the accent colour, and rows are
  28 px high.
- **Menu bar.** Notepad, File, Edit, View and Window menus with the usual shortcuts, among them ⌘, for
  settings, which opens the config file, and ⌘1–⌘5 for the pages.
- **Context menus** on entries and items.
- **Colour.** Neutral system greys with one accent, the orange of the app icon. Areas are coloured dots
  instead of filled tags.
- **Type.** The system font (Inter on Linux). Commands use title-style capitals, as on the Mac.
- **Lists beside a note.** On Notes, the cards become a compact list when a note is open.
- **Small windows.** When the columns don't fit, the sidebar steps aside first, then the list.
- **The editor.** Type, area and date share one quiet line under the title. When an item came from the
  Journal, "You wrote" shows the original words.

## Data

- `items.entry TEXT`: the words as written. Everything added to the inbox gets it, over MCP too. It follows
  the title and body while the item is unsorted, and never changes afterwards. Having an `entry` is what
  puts an item in the Journal.
- `items.source INTEGER`: the id of the entry an item was split from.
- `drafts(id, text)`: one row, the unsorted text in the writing area.
- **Migration:** both columns are added on open, and items waiting in the inbox get their `entry`. Items
  filed before v4 have no original words, so they are not in the Journal.
- **MCP:** items carry both fields and `add_item` takes `source`. A new `journal` view lists the entries.

## Non-goals

- Editing an entry's words after it is sorted.
- Sorting an entry again.
- A system-wide hotkey for Quick Entry.

## Approaches

1. **Entries are items that remember their words (chosen).** Two columns, and every existing view, MCP tool
   and deletion rule keeps working.
2. **A separate entries table.** A cleaner split between words and items, but filing, search, deletion and
   MCP would all need a second path.
3. **A restyle only.** Cheapest, but the writing would stay a one-line field and the words would still
   disappear.
