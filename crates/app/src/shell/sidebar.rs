//! The sidebar beside a note: its notebook's tree, kept on the note the window shows.
use super::frame::{Frame, Move, Shown};
use super::history::{Listing, Screen};
use super::notebook_page::{NotebookEvent, NotebookPage};
use gpui::{AnyElement, App, AppContext, Entity, Global, IntoElement, Window, px};
use note_page::style;
use notebook::Scope;

/// Narrower than this, a window shows the note alone.
const MIN_WINDOW: f32 = 640.;

/// Whether new windows show the sidebar: as the last toggle left it.
struct SidebarOpen(bool);
impl Global for SidebarOpen {}

pub(super) fn open_by_default(cx: &App) -> bool {
    cx.try_global::<SidebarOpen>().is_none_or(|s| s.0)
}

#[cfg(test)]
pub(super) fn set_open_by_default(open: bool, cx: &mut App) {
    cx.set_global(SidebarOpen(open));
}

impl Frame {
    /// Show the tree of the note's notebook, with the note selected; a note in no notebook has none.
    pub(super) fn sync_sidebar(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) {
        let Shown::Note(shell) = &self.shown else {
            return;
        };
        let s = shell.read(cx);
        let path = s.path.as_path().to_path_buf();
        let Scope::Folder(root) = s.notebook.read(cx).scope().clone() else {
            (self.sidebar, self._sidebar_events) = (None, None);
            return;
        };
        if self
            .sidebar
            .as_ref()
            .is_none_or(|p| p.read(cx).root != root)
        {
            let page = cx.new(|cx| NotebookPage::side(root, window, cx));
            self._sidebar_events = Some(cx.subscribe_in(&page, window, Self::on_sidebar));
            self.sidebar = Some(page);
        }
        if let Some(page) = &self.sidebar {
            page.update(cx, |p, cx| p.reveal_note(&path, cx));
        }
    }

    fn on_sidebar(
        &mut self,
        page: &Entity<NotebookPage>,
        event: &NotebookEvent,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) {
        match event {
            NotebookEvent::Open(path) => {
                if let Some(shell) = self.shell().cloned() {
                    shell.update(cx, |s, cx| s.open(path.clone(), window, cx));
                }
            }
            NotebookEvent::ShowPage => {
                let listing = Listing {
                    root: page.read(cx).root.clone(),
                    tree: true,
                    ..Listing::default()
                };
                self.go(Screen::Notebook(listing), Move::New, window, cx);
            }
        }
    }

    /// Whether the sidebar is drawn now.
    pub(super) fn shows_sidebar(&self, window: &Window) -> bool {
        matches!(self.shown, Shown::Note(_))
            && self.sidebar.is_some()
            && self.side_open
            && window.viewport_size().width >= px(MIN_WINDOW)
    }

    /// Show or hide the sidebar, here and in windows opened after.
    pub(super) fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) {
        let had_keys = self.sidebar_has_keys(window, cx);
        self.side_open = !self.side_open;
        cx.set_global(SidebarOpen(self.side_open));
        if had_keys {
            self.focus_page(window, cx);
        }
        cx.notify();
    }

    pub(super) fn sidebar_has_keys(&self, window: &Window, cx: &App) -> bool {
        self.sidebar
            .as_ref()
            .is_some_and(|p| p.read(cx).list.read(cx).contains_focus(window, cx))
    }

    /// Give the keys to the sidebar's tree.
    pub(super) fn focus_sidebar(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) {
        if let Some(page) = &self.sidebar {
            let list = page.read(cx).list.clone();
            list.update(cx, |l, cx| l.focus(window, cx));
            cx.notify();
        }
    }

    /// The note, with the sidebar beside it while it shows.
    pub(super) fn note_body(&self, window: &Window) -> Option<AnyElement> {
        let Shown::Note(shell) = &self.shown else {
            return None;
        };
        let side = self.sidebar.clone().filter(|_| self.shows_sidebar(window));
        Some(match side {
            Some(side) => ui_kit::split(
                "sidebar-split",
                &self.split,
                side,
                shell.clone(),
                style::palette(),
            )
            .into_any_element(),
            None => shell.clone().into_any_element(),
        })
    }
}
