//! The spine: the binder down the window's left, full height, on every screen. Its header holds the mark button
//! (opens the dashboard); the rest of the header drags the window. Below, the binder's tabs: Home as its cover, then each listed notebook in its colour, then a tab that
//! adds a notebook. The open tab, or the one under the pointer, stands out in front; the tab of an open drawer runs
//! into it.
use super::chrome;
use super::drawer::Book;
use super::frame::{Frame, Shown};
use super::registry::{listed, names, notebook_color};
use super::shown;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use note_page::style;
use ui_kit::{Icon, Tab};

/// The spine's width, and how far down its tabs start.
pub(super) const WIDTH: f32 = 40.;
pub(super) const TOP: f32 = 44.;
/// The face the tabs' names are drawn in.
pub(super) const FONT: &[u8] = note_page::SANS_MEDIUM;
/// Element id of the mark button.
pub(super) const MARK: &str = "mark";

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

    /// The spine: a header strip with the mark, and the tabs below. Hovering the tabs area opens the drawer;
    /// the header strip is outside that hover zone.
    pub(super) fn spine(&self, tabs: Vec<Tab>, cx: &mut Context<Self>) -> AnyElement {
        let header = chrome::HEADER_HEIGHT;
        let top = div()
            .flex_none()
            .relative()
            .w_full()
            .h(header)
            .flex()
            .child(chrome::drag_area())
            .child(
                // Occluded so a press on the mark does not start a window move.
                div()
                    .absolute()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().occlude().child(self.mark(cx))),
            );
        let area = self.drawer.spine.clone();
        let bounds = gpui::canvas(move |b, _, _| area.set(Some(b)), |_, _, _, _| {});
        let weak = cx.weak_entity();
        let opener = ui_kit::hover_zone("spine", move |over, window, cx| {
            _ = weak.update(cx, |f, cx| f.hover_area(true, over, window, cx));
        })
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .child(bounds.absolute().size_full())
        .child(ui_kit::binder(
            tabs,
            WIDTH,
            // Offset so tabs start at `TOP` in window coordinates, matching the drawer's sheet.
            TOP - f32::from(header),
            FONT,
            (style::paper(), style::edge(), style::ink()),
        ));
        div()
            .flex_none()
            .w(px(WIDTH))
            .h_full()
            .flex()
            .flex_col()
            .child(top)
            .child(opener)
            .into_any_element()
    }

    /// The mark button: muted at rest, accent and ink on hover. Opens the dashboard; disabled while it is shown.
    fn mark(&self, cx: &mut Context<Self>) -> ui_kit::Button {
        let pal = ui_kit::Palette {
            ink: style::muted(),
            ..style::palette()
        };
        let quiet = crate::banner::mark(18., style::muted(), style::muted());
        let lit = crate::banner::mark(18., style::accent(), style::ink());
        let here = matches!(self.shown, Shown::Dashboard(_));
        let key = super::header::home_shortcut(cfg!(target_os = "macos"));
        ui_kit::Button::new(MARK, "", pal)
            .label("Dashboard")
            .about(format!("Dashboard ({key})"))
            .body(quiet)
            .lit(lit)
            .disabled(here)
            .size(px(28.))
            .on_click(cx.listener(|f, _, window, cx| f.go_home(window, cx)))
    }
}
