//! The spine: the binder down the window's left, full height, on every screen. Its header is free space that moves
//! the window. Below, the binder's tabs: Home as its cover, then each listed notebook in its colour, then a tab that
//! adds a notebook. The open tab, or the one under the pointer, stands out in front; the tab of an open drawer runs
//! into it.
use super::chrome;
use super::drawer::Book;
use super::frame::Frame;
use super::registry::{listed, names, notebook_color};
use super::shown;
use gpui::{
    AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::FluentBuilder,
    px,
};
use note_page::style;
use ui_kit::{Icon, Tab};

/// The spine's width, and how far down its tabs start.
pub(super) const WIDTH: f32 = 40.;
pub(super) const TOP: f32 = 44.;
/// The face the tabs' names are drawn in.
pub(super) const FONT: &[u8] = note_page::SANS_MEDIUM;

impl Frame {
    /// The binder's tabs, top to bottom: the cover, Home, then the notebooks, then one that adds a notebook.
    pub(super) fn tabs(&self, window: &Window, cx: &mut Context<Self>) -> Vec<Tab> {
        // The tab of the book the drawer shows runs into the drawer; the tab of what the page shows, into the page;
        // and the one under the pointer stands out over them.
        let shown = self
            .drawer_shown(window)
            .then(|| self.drawer.chosen.clone());
        let page = self.context_book(cx);
        let hovered = self.drawer.hovered.clone();
        let (names, home_dir) = (names(cx), shown::home());
        let listed = listed(cx);
        let books = std::iter::once(Book::Home).chain(listed.iter().cloned().map(Book::Folder));
        let mut tabs: Vec<Tab> = books
            .map(|book| {
                let (name, tint, id) = match &book {
                    Book::Home => (
                        "Home".to_owned(),
                        (style::muted(), style::chip()),
                        "tab-home".to_owned(),
                    ),
                    Book::Folder(root) => (
                        shown::notebook(root, &names, home_dir.as_deref()),
                        notebook_color(root, cx),
                        format!("tab-{}", runtime::encode_path(root)),
                    ),
                };
                let (click, hover, weak) = (book.clone(), book.clone(), cx.weak_entity());
                let mut tab = Tab::new(
                    id,
                    name,
                    tint,
                    cx.listener(move |f, _, window, cx| f.toggle_tab(&click, window, cx)),
                    move |over, _, cx| {
                        let book = hover.clone();
                        _ = weak.update(cx, |f, cx| f.hover_tab(book, over, cx));
                    },
                );
                if let Book::Folder(root) = &book {
                    let (menu, weak) = (root.clone(), cx.weak_entity());
                    tab.on_menu = Some(std::rc::Rc::new(move |at, window, cx| {
                        let root = menu.clone();
                        _ = weak.update(cx, |f, cx| f.tab_menu(root, at, window, cx));
                    }));
                } else {
                    tab.icon = Some(Icon::House);
                }
                tab.front = hovered.as_ref() == Some(&book);
                tab.joined = shown.as_ref() == Some(&book);
                tab.merged = page == book && !tab.joined;
                tab
            })
            .collect();
        // The last tab lists one more notebook.
        let weak = cx.weak_entity();
        let mut add = Tab::new(
            "tab-add",
            "Add a notebook",
            (style::muted(), style::chip()),
            cx.listener(|f, _, window, cx| f.add_notebook(window, cx)),
            move |over, _, cx| {
                _ = weak.update(cx, |f, cx| {
                    f.drawer.over_add = over;
                    cx.notify();
                })
            },
        );
        add.icon = Some(Icon::Plus);
        add.front = self.drawer.over_add;
        tabs.push(add);
        tabs
    }

    /// The spine's faint tint, as a binder's, so the page's own tab shows white against it. It lies under everything
    /// in the spine's column, the sheet a docked drawer's tab runs into among it. Rounded on its left corners in a
    /// floating client-decorated window so it stays inside the frame's border (GPUI clips only to a rectangle).
    pub(super) fn spine_ground(window: &Window) -> AnyElement {
        let tint = ui_kit::solid(style::ink().opacity(0.035), style::paper());
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(px(WIDTH))
            .bg(tint)
            .when(chrome::is_floating(window), |d| {
                d.rounded_l(px(chrome::WINDOW_RADIUS - 1.))
            })
            .into_any_element()
    }

    /// The spine: its tabs under a strip that drags the window. The pointer resting on it opens the drawer.
    pub(super) fn spine(&self, tabs: Vec<Tab>, cx: &mut Context<Self>) -> AnyElement {
        let top = chrome::drag_area()
            .flex_none()
            .w_full()
            .h(chrome::HEADER_HEIGHT);
        let area = self.drawer.spine.clone();
        let mark = gpui::canvas(move |b, _, _| area.set(Some(b)), |_, _, _, _| {});
        let weak = cx.weak_entity();
        ui_kit::hover_zone("spine", move |over, window, cx| {
            _ = weak.update(cx, |f, cx| f.hover_area(true, over, window, cx));
        })
        .flex_none()
        .child(mark.absolute().size_full())
        .relative()
        .w(px(WIDTH))
        .h_full()
        .child(top)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(ui_kit::binder(
                    tabs,
                    WIDTH,
                    TOP,
                    FONT,
                    (style::paper(), style::edge(), style::ink()),
                )),
        )
        .into_any_element()
    }
}
