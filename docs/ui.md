# Notepad UI

How the app looks and why. The Journal has its own page, [journal.md](journal.md), and so does writing notes,
[notes.md](notes.md).

## The idea

The writing comes first and everything else stays quiet. The app should feel like one that shipped with the Mac:
a translucent sidebar, full-height columns, system greys, one accent colour, a menu bar that does everything, and
no decoration that isn't telling you something. On Linux it is the same app, with an opaque sidebar and Ctrl for ⌘.

What we take from each:
- **Apple Notes and Mail:** full-height columns with their own toolbars; a compact list beside an open note;
  muted counts in the sidebar.
- **Day One and Bear:** a page to write in that is ready when the app opens; entries under day headings.
- **Reminders:** round checkboxes, coloured dots for lists, dates in muted text.
- **Notion:** properties under the title, a "…" menu, quick find.

## Layout

```
┌──────────────┬──────────────────────┬──────────────────────────┬───────────────┐
│ ● ● ●      ⊟ │ Notes          +  ✎  │ Edit|Read     📌 ✦ … ✕   │ Claude   📰 ✦ │  52 px toolbars
│ ⌕ Search  ⌘K │ ≡ Filter  Areas|Rec… │ Sourdough schedule       │               │
│              │                      │ Note ▾  ◇ Home  ▦ Add …  │  messages     │
│ ✎ Journal  1 │ Pinned               │ ──────────────────────── │               │
│ ☀ Today    3 │ ▌Sourdough schedule▐ │ the text                 │               │
│ …            │ Friends              │                          │               │
│ 🗑 ⏱         │ Gift ideas           │ Edited …        64 words │ ╭ Message… ↑╮ │
└──────────────┴──────────────────────┴──────────────────────────┴───────────────┘
     232 px            336 px                  the rest             360 to 280 px
```

- **No item open:** the page is a centred column with 680 px of text at most.
- **Item open:** the list is 336 px and the item takes the rest, at least 300 px.
- **Brief and Agent** share one column on the right, so opening one closes the other. Their two buttons stay in
  the top right corner of the window.
- **Narrow windows:** when the columns don't fit, the sidebar steps aside first, then the list. They come back
  when there is room.

There is no title bar strip. Each column's toolbar moves the window, and the first one leaves room for the traffic
lights. When Linux asks the app to draw its own window buttons, a standard title bar appears above everything.

## Parts

**Sidebar.** Search on top, then Journal, Today, Upcoming, Tasks and Notes; the areas, each with a dot; and
Recently Deleted and Jobs at the bottom. Rows are 28 px with a muted count. The count beside Journal is what still
waits to be sorted. While the AI works, a line at the bottom says at what; after a failure it holds the error.

**Rows.** A round checkbox for a task, a clock for an event, a page for a note. Then the title with a line of the
text under it, and the area and date in muted text at the right. A date that has passed takes the accent colour,
never red.

**Notes.** Cards, two or three across. When a note is open they become a compact list.

**Editor.** A title, one line of properties (kind, area, date), then the text at 15 px. An item from the Journal
shows "You wrote" with the original words. When it was edited and the word count stand at the bottom.

**Agent.** Your messages in bubbles on the right, the replies as plain text. Tool calls fold into one muted line.

**Empty states.** An icon, a short line and a hint on what to do next.

**Menus.** Everything has a place in the menu bar on macOS. A right-click on an entry or an item gives its actions.
Commands use title-style capitals.

## Tokens

They live in [`theme.json`](../src/ui/theme.json) and [`style.rs`](../src/ui/style.rs).

| Token | Light | Dark |
| --- | --- | --- |
| page | `#FFFFFF` | `#1E1E20` |
| sidebar (72% opaque on macOS) | `#F3F3F5` | `#28282A` |
| grouped rows, cards | `#F5F5F7` | `#28282B` |
| border | `#E4E4E8` | `#38383C` |
| text | `#1D1D1F` | `#F2F2F4` |
| muted text | `#65656A` | `#A6A6AB` |
| accent fill | `#C2501B` | `#C4521F` |
| accent text, icons | `#B3470F` | `#FF9B66` |
| selection | `#FBEAE1` | `#46291B` |

Text is at least 4.5:1 on every one of these surfaces, muted text and accent text included.

**Areas** take one of eight system colours, chosen by hashing the name, so an area keeps its colour. The colour is
only ever a dot; the name beside it is text.

**Type.** The system font on macOS; on Linux Inter when installed, otherwise the system font. Text you write is
15 px, lists and controls are 13, secondary text 12, headings 11 semibold.

**Shape.** Corners of 6 to 10 px on controls, rows and groups, and 12 px on the writing area. Hairlines between
columns. Icons are Lucide, through gpui-kit.

## Non-goals

- Resizable or draggable columns.
- Custom window decorations on Linux.
- Animation beyond the spinner and the thinking dots.

## Approaches

1. **Our own layout on gpui-kit's building blocks (chosen).** `TitleBar` as a toolbar per column, `Command`,
   menus, notifications and icons are theirs; the layout is ours.
2. **gpui-kit's `Dock` and `Sidebar` wholesale.** Dragging and resizing for free, but it looks like an IDE and
   would take more code to restyle than to write.
3. **AppKit views through `objc2`.** Truly native controls, but macOS only, and every screen would exist twice.
