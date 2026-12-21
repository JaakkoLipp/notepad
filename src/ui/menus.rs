//! The menu bar and the keyboard shortcuts.

use gpui_kit::component::input::{Copy, Cut, Escape, Paste, Redo, SelectAll, Undo};
use gpui_kit::*;

use super::{
    Export, GoJournal, GoNotes, GoTasks, GoToday, GoUpcoming, NewEntry, NewNote, NextItem, PrevItem, QuickFind,
    SortNow, TodaysNote, ToggleBrief, ToggleChat, ToggleSidebar, editor, editor_body,
};
use crate::config;

/// Shortcuts for the whole window live in this context: a binding with none would outrank the editor's own.
pub const WINDOW: &str = "Workspace";

actions!(app, [Quit, Hide, HideOthers, ShowAll, Settings, Minimize, Zoom, CloseWindow]);

pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Settings, cx| cx.open_with_system(&config::path()));
    cx.on_action(|_: &Minimize, cx| on_window(cx, |window| window.minimize_window()));
    cx.on_action(|_: &Zoom, cx| on_window(cx, |window| window.zoom_window()));
    cx.on_action(|_: &CloseWindow, cx| on_window(cx, |window| window.remove_window()));

    cx.bind_keys([
        KeyBinding::new(shortcut("n"), NewEntry, Some(WINDOW)),
        KeyBinding::new(shortcut("shift-n"), NewNote, Some(WINDOW)),
        KeyBinding::new(shortcut("k"), QuickFind, Some(WINDOW)),
        KeyBinding::new(shortcut("1"), GoJournal, Some(WINDOW)),
        KeyBinding::new(shortcut("2"), GoToday, Some(WINDOW)),
        KeyBinding::new(shortcut("3"), GoUpcoming, Some(WINDOW)),
        KeyBinding::new(shortcut("4"), GoTasks, Some(WINDOW)),
        KeyBinding::new(shortcut("5"), GoNotes, Some(WINDOW)),
        KeyBinding::new(shortcut("\\"), ToggleSidebar, Some(WINDOW)),
        KeyBinding::new(shortcut("j"), ToggleChat, Some(WINDOW)),
        KeyBinding::new(shortcut("b"), ToggleBrief, Some(WINDOW)),
        KeyBinding::new("alt-up", PrevItem, Some(WINDOW)),
        KeyBinding::new("alt-down", NextItem, Some(WINDOW)),
        KeyBinding::new("escape", Escape, Some(editor::CONTEXT)),
        KeyBinding::new(shortcut("e"), editor::ToggleMode, Some(editor::CONTEXT)),
        KeyBinding::new(shortcut("b"), editor::Bold, Some(editor_body::BODY)),
        KeyBinding::new(shortcut("i"), editor::Italic, Some(editor_body::BODY)),
        KeyBinding::new(shortcut("shift-l"), editor::Checklist, Some(editor_body::BODY)),
        KeyBinding::new(shortcut("q"), Quit, None),
        KeyBinding::new(shortcut(","), Settings, None),
    ]);
    if cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("cmd-h", Hide, None),
            KeyBinding::new("alt-cmd-h", HideOthers, None),
            KeyBinding::new("cmd-m", Minimize, None),
            KeyBinding::new("cmd-w", CloseWindow, None),
        ]);
    }

    cx.set_menus([
        Menu::new("Notepad").items([
            MenuItem::action("Settings…", Settings),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide Notepad", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit Notepad", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Entry", NewEntry),
            MenuItem::action("New Note", NewNote),
            MenuItem::action("Today's Note", TodaysNote),
            MenuItem::separator(),
            MenuItem::action("Sort Now", SortNow),
            MenuItem::separator(),
            MenuItem::action("Export Notes as Markdown", Export),
            MenuItem::separator(),
            MenuItem::action("Close", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
            MenuItem::separator(),
            MenuItem::action("Find…", QuickFind),
        ]),
        Menu::new("View").items([
            MenuItem::action("Journal", GoJournal),
            MenuItem::action("Today", GoToday),
            MenuItem::action("Upcoming", GoUpcoming),
            MenuItem::action("Tasks", GoTasks),
            MenuItem::action("Notes", GoNotes),
            MenuItem::separator(),
            MenuItem::action("Previous Item", PrevItem),
            MenuItem::action("Next Item", NextItem),
            MenuItem::separator(),
            MenuItem::action("Toggle Sidebar", ToggleSidebar),
            MenuItem::action("Morning Brief", ToggleBrief),
            MenuItem::action("Agent", ToggleChat),
        ]),
        Menu::new("Window").items([MenuItem::action("Minimize", Minimize), MenuItem::action("Zoom", Zoom)]),
    ]);
}

fn on_window(cx: &mut App, act: fn(&mut Window)) {
    if let Some(window) = cx.active_window() {
        window.update(cx, |_, window, _| act(window)).ok();
    }
}

fn shortcut(key: &str) -> &'static str {
    format!("{}-{key}", if cfg!(target_os = "macos") { "cmd" } else { "ctrl" }).leak()
}
