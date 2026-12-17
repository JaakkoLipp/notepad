# Notepad UI (v2)

## Why

v1 worked but looked like a form:
- a text-only sidebar;
- a full-width input bar;
- lists with no sense of where you are;
- an editor built from boxes.

v2 changes only how the app looks and feels, with no new data features. The bar to clear: as calm as Apple
Notes, as clear as Notion, and as alive as Discord. v3 builds on it for writing notes: see
[notes.md](notes.md).

## What we take from each

- **Apple Notes:** three panes (sidebar, list, note); notes shown as cards; round checkboxes; a muted
  "Edited …" line above the note; muted counts beside folders; a paper feel.
- **Notion:** a large page title; content in a centered column of limited width; properties under the title;
  a "…" menu instead of loose buttons; quick find with Ctrl/Cmd+K; soft coloured tags; a welcome page.
- **Discord:** a title bar that holds the side-panel toggles; chat messages with an avatar, a name and a
  time; a "thinking" indicator; a pill-shaped composer; a status panel at the bottom of the sidebar;
  tooltips on icon buttons; toasts with an Undo.
- **Google Keep:** the "Take a note…" card at the top of the page.

## Layout

```
┌ ⊟ ───────────────── [ ⌕ Search or jump to…  Ctrl K ] ──────────────── 📰  ✦ ┐  title bar
│ ☀ Today      4 │  ☀ Today                            │                         │
│ ▦ Upcoming   6 │    Tuesday 15 December              │   Brief or Agent        │
│ ⇩ Inbox      2 │  ╭───────────────────────────────╮  │   column (toggled)      │
│ ▤ Notes      5 │  │ + Take a note, a task, an idea │  │                         │
│ ✓ Tasks      7 │  ╰───────────────────────────────╯  │                         │
│                │  ○ Renew passport    Home  Today    │                         │
│ Areas          │    Photos first, then the form…     │                         │
│ ● Health     1 │  ○ Call the dentist  Health 09:30   │                         │
│ ● Home       3 │  ◷ Lunch with Aino   Friends 12:00  │                         │
│                │                                     │                         │
│ ⏱ Jobs         │                                     │                         │
│ ⟳ Filing 2 …   │                                     │                         │
└────────────────┴─────────────────────────────────────┴─────────────────────────┘
```

- **No item open:** the page is a centered column, 760 px at most.
- **Item open:** the list is 320 px and the note takes the rest of the width (at least 300 px), as in
  Apple Notes.
- **Brief and Agent:** they share one panel on the right, so opening one closes the other. The panel is
  360 px and narrows to 280 px when space is short.
- **Narrow windows:** when an item and the panel are both open and the window is under 1150 px wide,
  the sidebar steps aside until there is room.

## Parts

**Title bar** (gpui-kit `TitleBar`). On macOS the traffic lights sit inside it; on Linux the window manager
keeps its own title bar and ours works as a toolbar. It holds:
- on the left, a sidebar toggle;
- in the middle, a quick-find pill with its keyboard hint;
- on the right, icon toggles for Brief (newspaper) and Agent (sparkles), each with a tooltip and a
  selected state.

**Sidebar** (240 px):
- **Rows:** 32 px high, each with an icon, a label and a muted count at the right. The current page gets
  a soft fill and medium weight.
- **Areas:** listed under a small muted heading, each with a coloured dot.
- **Bottom:** Jobs, then an activity panel. While the AI works it shows a spinner and a plain sentence
  ("Filing your inbox…"). After a failure it shows the error with a dismiss button. When there is nothing
  to say it is hidden.

**Page header:** an icon, a 24 px title and a muted subtitle. The subtitle is the date on Today, "Next two
weeks" on Upcoming, and the item count elsewhere.

**Capture card** (Keep's "Take a note…"):
- a rounded card with a + icon, a borderless input and an ↵ hint;
- after Enter it shows "Saved to Inbox ✓" for two seconds;
- on Jobs it is replaced by the jobs list.

**Rows:**
- **Leading mark:** a round checkbox for tasks (filled with the accent when done, title struck through and
  muted); a clock for events; a quiet dot for Inbox items, which becomes a spinner while filing runs.
- **Text:** the title, with the first line of the body below it in muted text.
- **Right side:** the area as a coloured tag, and a due chip with an icon. Overdue chips use the accent
  colour, never red.
- **States:** hover and selection are soft fills with 8 px corners.

**Notes:** a grid of 220 px cards, like Keep and Apple Notes gallery view. Each card has:
- the title;
- up to six lines of body;
- a footer with the area tag and the edit date.

The open card gets an accent border.

**Editor** (a Notion page):
- **Top line:** a muted "Edited 15 Dec, 23:12" on the left; a "…" menu (Delete) and a close button on the
  right.
- **Title:** borderless, 22 px, semibold.
- **Properties:** Type (task, note or event, from a menu), Area and Due, as quiet labelled rows.
- **Body:** a borderless writing area.
- **Closing:** Esc closes the pane.
- **Delete:** shows a toast, "Deleted ‘…’", with an Undo.

**Agent column** (Discord):
- **Header:** the CLI's name (Claude or Codex) and a "New chat" icon button.
- **Messages:** an avatar, a name, the time and the text. Tool calls fold into one muted line ("Used
  list_areas, add_item").
- **While it works:** animated dots with "Claude is thinking…".
- **Empty state:** an icon, one line and four suggestion chips. Clicking a chip sends it.
- **Composer:** a pill-shaped input, "Message Claude…", with a send button.

**Brief column:**
- a masthead: "Morning Brief" and the date;
- the markdown with room to breathe;
- when there is no brief, an empty state with a "Write one now" button that runs the brief prompt.

**Jobs page:** a card per job with:
- the name;
- the schedule in words ("At 06:30");
- a status dot: sage for ok, accent for a failure;
- a play button, and a "…" menu holding Remove.

**Quick find** (gpui-kit `Command` in a dialog, opened with Ctrl/Cmd+K or the title-bar pill):
- **Go to:** the views, then the areas.
- **Items:** found by title or body as you type.

Enter goes to the page, or opens the item in its home view.

**Empty states:** a large muted icon, one short line and a hint. For example:
- "Nothing due today" / "Enjoy the calm. Ctrl N captures anything."
- "Inbox zero" / "New captures wait here until the AI files them."

**Welcome note:** on a new notebook, a "Welcome to Notepad" note explains capture, views, the columns,
jobs and the shortcuts, like Notion's getting-started page.

## Tokens

| Token | Light | Dark |
| --- | --- | --- |
| page | `#FAF7F2` | `#1C1917` |
| sidebar, columns | `#F1EBE1` | `#23201C` |
| card, popover | `#FFFDF9` | `#2A2622` |
| border | `#E6DED1` | `#3A342E` |
| text | `#37312B` | `#EDE7DE` |
| muted text | `#6F6357` | `#A89C8E` |
| accent fill | `#B35C33` | `#E08B5B` |
| accent text, links | `#9E4F2A` | `#E8A07A` |
| accent soft (selection) | `#F4E1D4` | `#3D2C22` |
| hover | `#E8DFD1` | `#312B26` |
| done (sage) | `#6E8C61` | `#8FAF80` |

Muted text is at least 4.5:1 on every surface, and so is accent text on page, sidebar and card.

**Area tags:** eight soft hues in light and dark (terracotta, ochre, sage, teal, blue, plum, rose,
sand). The hue is chosen by hashing the area's name, so an area always keeps its colour. Tag text is at
least 5:1 on its background.

**Type:** Inter when installed, otherwise the system font. Sizes are 24 for page titles, 22 for the note
title, 14 for body text, 12 for secondary text and 11 for labels.

**Shape and icons:** spacing in 4 px steps, corners of 8 px (12 px for cards), and no shadows except a
faint one on the capture card. Icons are Lucide, through gpui-kit.

## Keyboard

| Keys | |
| --- | --- |
| Ctrl/Cmd+K | quick find |
| Ctrl/Cmd+N | capture |
| Ctrl/Cmd+Shift+N | new note |
| Alt+↑, Alt+↓ | previous and next item |
| Ctrl/Cmd+J, Ctrl/Cmd+B | Agent, Brief |
| Ctrl/Cmd+\ | sidebar |
| Esc | close the open item or dialog |

## Non-goals

- New data features. The store gains only what the UI needs: counts, and restoring a deleted item for
  Undo.
- Resizable or draggable panes.
- Custom window decorations on Linux.
- Animation beyond the spinner and the thinking dots.

## Approaches

1. **Restyle the v1 components in place.** This is the least change, but it brings no title bar, no three
   panes, no quick find and no undo.
2. **Rebuild the layout ourselves on gpui-kit's building blocks (chosen).** The building blocks are
   `TitleBar`, `Command`, dropdown menus, notifications, `Tag`, `Kbd`, `Spinner` and the Lucide icons;
   the layout is ours. This gets the most polish for the least code and keeps the warm look under our
   control.
3. **Adopt gpui-kit's `Dock` and `Sidebar` wholesale.** This brings dragging and resizing for free, but its
   generic look fights the calm one and would take more code to restyle than to write.
