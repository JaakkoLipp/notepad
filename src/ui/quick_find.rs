use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::{ActiveTheme, Icon, WindowExt};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::page::page_title;
use super::sidebar::PAGES;
use super::{Page, Panel, Workspace};
use crate::store::{Item, Kind, Store, View};

const LIMIT: usize = 20;

#[derive(Clone, Copy)]
pub enum QuickAction {
    NewNote,
    TodaysNote,
    Export,
}

const ACTIONS: [(IconName, &str, QuickAction); 3] = [
    (IconName::SquarePen, "New Note", QuickAction::NewNote),
    (IconName::NotebookText, "Today's Note", QuickAction::TodaysNote),
    (IconName::Download, "Export Notes as Markdown", QuickAction::Export),
];

pub enum QuickFindEvent {
    Do(QuickAction),
    Go(Page),
    Open(i64),
    Cancel,
}

pub struct QuickFind {
    store: Rc<Store>,
    pages: Vec<Page>,
    items: Vec<Item>,
    state: Entity<CommandState>,
}

impl EventEmitter<QuickFindEvent> for QuickFind {}

impl QuickFind {
    pub fn new(store: Rc<Store>, pages: Vec<Page>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = cx.new(|cx| CommandState::new(window, cx));
        let mut finder = Self { store, pages, items: Vec::new(), state };
        finder.search("");
        finder
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    fn search(&mut self, query: &str) {
        self.items = self.store.search(query).unwrap_or_default().into_iter().take(LIMIT).collect();
    }
}

fn kind_icon(kind: Kind) -> IconName {
    match kind {
        Kind::Inbox => IconName::CircleDashed,
        Kind::Task => IconName::CircleCheck,
        Kind::Note => IconName::StickyNote,
        Kind::Event => IconName::Calendar,
        Kind::Brief => IconName::Newspaper,
    }
}

impl Render for QuickFind {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let actions = ACTIONS.iter().map(|&(icon, label, _)| CommandItem::new().label(label).icon(Icon::new(icon)));
        let pages = self.pages.iter().map(|page| {
            let (icon, title) = page_title(page);
            CommandItem::new().label(title).icon(Icon::new(icon))
        });
        let items = self.items.iter().map(|item| {
            CommandItem::new()
                .label(item.title.clone())
                .icon(Icon::new(kind_icon(item.kind)))
                .keywords([item.body.clone()])
        });
        let (on_query, on_confirm, on_cancel) =
            (cx.entity().downgrade(), cx.entity().downgrade(), cx.entity().downgrade());
        let muted = cx.theme().muted_foreground;
        Command::new(&self.state)
            .placeholder("Search or jump to…")
            .bordered(false)
            .max_h(px(360.))
            .group(CommandGroup::new().label("Actions").items(actions))
            .group(CommandGroup::new().label("Go To").items(pages))
            .group(CommandGroup::new().label("Items").items(items))
            .empty(move |_, _, _| div().p_4().text_sm().text_color(muted).child("No matches"))
            .on_query(move |query, _, cx| {
                on_query
                    .update(cx, |this, cx| {
                        this.search(query);
                        cx.notify();
                    })
                    .ok();
            })
            .on_cancel(move |_, cx| {
                on_cancel.update(cx, |_, cx| cx.emit(QuickFindEvent::Cancel)).ok();
            })
            .on_confirm(move |path, _, cx| {
                on_confirm
                    .update(cx, |this, cx| {
                        let event = match path.section {
                            0 => ACTIONS.get(path.row).map(|&(_, _, action)| QuickFindEvent::Do(action)),
                            1 => this.pages.get(path.row).cloned().map(QuickFindEvent::Go),
                            _ => this.items.get(path.row).map(|item| QuickFindEvent::Open(item.id)),
                        };
                        if let Some(event) = event {
                            cx.emit(event);
                        }
                    })
                    .ok();
            })
    }
}

impl Workspace {
    pub(super) fn quick_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pages = PAGES.iter().map(|(_, _, page)| page.clone());
        let areas = self.areas.iter().map(|area| Page::Items(View::Area(area.clone())));
        let pages = pages.chain(areas).chain([Page::Items(View::Deleted), Page::Jobs]).collect();
        let finder = cx.new(|cx| QuickFind::new(self.store.clone(), pages, window, cx));
        self.finder = Some(cx.subscribe_in(&finder, window, |this, _, event, window, cx| match event {
            QuickFindEvent::Do(action) => {
                window.close_dialog(cx);
                match action {
                    QuickAction::NewNote => this.new_note(window, cx),
                    QuickAction::TodaysNote => this.open_journal(window, cx),
                    QuickAction::Export => this.export(window, cx),
                }
            }
            QuickFindEvent::Go(page) => {
                window.close_dialog(cx);
                this.go(page.clone(), window, cx);
            }
            QuickFindEvent::Open(id) => {
                window.close_dialog(cx);
                this.reveal(*id, window, cx);
            }
            QuickFindEvent::Cancel => this.rest_focus(window, cx),
        }));
        finder.update(cx, |finder, cx| finder.focus(window, cx));
        window.open_dialog(cx, move |dialog, _, cx| {
            dialog.w(px(600.)).p_0().bg(cx.theme().popover).close_button(false).child(finder.clone())
        });
    }

    pub(super) fn reveal(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let item = self.store.get(id);
        let Some(item) = self.report(item) else {
            return cx.notify();
        };
        let page = match item.kind {
            Kind::Inbox => Page::Journal,
            Kind::Task => Page::Items(View::Tasks),
            Kind::Note => Page::Items(View::Notes),
            Kind::Event => Page::Items(View::Upcoming),
            Kind::Brief => {
                self.panel = Some(Panel::Brief);
                return cx.notify();
            }
        };
        self.go(page, window, cx);
        self.open(id, window, cx);
    }
}
