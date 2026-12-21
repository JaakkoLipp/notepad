# Notes (v3)

## Why

Notepad files what you dump into it, but writing a note is second-class today:
- you cannot start a note yourself;
- the body is a plain text box;
- checklists are text;
- nothing can be pinned;
- a deleted note is gone once its toast fades;
- notes cannot point at each other.

v3 makes Notepad a good place to write and keep notes, taking the best of several apps:
- **Apple Notes:** start a note at once, and a calm editor;
- **Keep:** checklists and pins;
- **Bear and Obsidian:** Markdown, and links between notes;
- the AI as an editor you can hand a note to.

## Writing

- **New note.** Ctrl/Cmd+Shift+N, a New Note button on the Notes and area pages, the File menu, or quick find. It
  opens the editor with the cursor in the title, in the current area when on an area page. A note
  closed with no title and no text is discarded.
- **Edit and Read.**
  - **Switching:** the top bar has an Edit/Read switch (Ctrl/Cmd+E).
  - **Read** renders the Markdown: headings, lists, quotes, code and links.
  - **Which mode opens:** notes that have text open in Read; new and empty ones open in Edit.
  - **Double-clicking** the text in Read switches to Edit.
- **Checklists.** `- [ ]` lines are checkboxes in Read. Clicking one ticks it (`- [x]`) and saves.
- **Formatting bar** (Edit only): heading, bold, italic, list, checklist, quote, code, link to a note.
  Inside the editor:
  - Ctrl/Cmd+B for bold;
  - Ctrl/Cmd+I for italic;
  - Ctrl/Cmd+Shift+L for a checklist item.
- **Links between notes.**
  - **Rendering:** `[[Title]]` shows as a link in Read.
  - **Clicking:** opens the note with that title, or creates it in the same area if none exists.
  - **Backlinks:** a "Linked from" list at the bottom of Read shows the notes that link here.
- **Footer:** the word count.
- **Live updates.** When the AI or another MCP client changes the open note, its fields update, except
  the one you are typing in.

## Organizing

- **Pins.** The editor top bar and each note card have a pin. Pinned notes come first on the Notes page.
- **Notes page controls.**
  - **Filter field:** "Filter Notes" matches title and body as you type.
  - **Grouping switch:** Areas, or Recent (Today, Yesterday, Previous 7 days, Previous 30 days, then by
    month).
  - **New Note** button.
- **Today's note.**
  - **What it is:** one journal note per day, titled for example "Wednesday 16 December 2026", in the
    area Journal.
  - **Where it opens from:** the File menu, or quick find.
  - **Created on first use.** If it was deleted, opening it brings it back.
- **Stepping through items.** Alt+↑/↓ moves to the previous or next item in the current list, and the
  open note follows, as in Apple Notes' list.

## Safety

- **Recently Deleted.**
  - **Deleting** moves an item to Recently Deleted, with a toast: "Moved to Recently Deleted", with an
    Undo.
  - **The page** sits in the sidebar above Jobs. Each item has Restore, and Delete forever behind a
    confirmation.
  - **Clean-up:** items deleted more than 30 days ago are removed when the app starts.

## AI on a note

- **The ✦ menu** in the editor top bar has four actions: Extract Tasks, Tidy Up, Summarize, and
  Suggest Title and Area.
- **How they run:** each one opens the Agent panel and sends a prompt about the note. The agent works
  through MCP, and the open note updates as it goes.
- **MCP changes:** a new `get_item {id}` tool, and items carry `pinned`.

## Export

- `notepad export <folder>`, or Export Notes as Markdown in quick find (which writes to
  `~/Documents/Notepad`).
- Each note becomes `<area>/<title>.md`. Duplicate titles in one area get " (2)", " (3)" and so on.

## Carried-over polish

- Closing the editor on the Journal puts the cursor back in the writing area.
- Area dots use mid-tone colours.
- Typing in the editor still saves on every keystroke, but lists reload at most every 300 ms.

## Data

- **New columns:** `items` gains `pinned INTEGER NOT NULL DEFAULT 0` and `deleted TEXT` (when it was
  deleted). Existing notebooks are migrated when opened: `ALTER TABLE` for each missing column.
- **Deleted items are hidden** from every view, search, count and area list. `View::Deleted` lists them,
  newest first.
- **Store changes:**
  - `delete` becomes soft, joined by `undelete`, `purge` and `purge_deleted_before`;
  - `ensure` inserts an item by `ext`, or brings it back if it was deleted, keeping its content;
  - `find_title` finds a note by title for links;
  - `restore(&Item)` from v2 is removed, since soft delete keeps the row and its id.

## Non-goals

- A block editor, rich-text WYSIWYG, images, attachments or sync.
- Version history beyond Recently Deleted.
- Autocomplete for links.

## Anti-goals

- Losing text. Nothing you wrote disappears without passing through Recently Deleted; notes that were
  left empty are the one exception.
- Surprises from the AI. Its actions run only when asked, and their work shows in the Agent panel.

## Approaches

1. **Markdown text, plus a rendered Read mode (chosen).** Read uses gpui-kit's `TextView`, with
   `on_task_toggle` and `on_link_click`. Storage stays plain text that the AI and MCP read easily,
   checklists are clickable, and the code is small.
2. **A code editor with Markdown highlighting** (tree-sitter). Styling is live, but the checklists
   cannot be clicked, it looks like code, and it adds a heavier build.
3. **A Notion-style block editor.** It would take weeks and be a different product.

## Testing

- **Unit tests:**
  - the store: migration of a v2 notebook, soft delete across views, purge, `ensure`, pins;
  - the Markdown helpers: toggling a task, wiki links, line starts;
  - export.
- **The UI** is checked by driving it under Xvfb and looking at screenshots.
