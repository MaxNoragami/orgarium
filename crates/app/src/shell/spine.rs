//! The spine: the binder down the window's left, full height, on every screen. Its header is free space that moves
//! the window. Below, the binder's tabs: Home as its cover, then each listed notebook in its colour. The open tab,
//! or the one under the pointer, stands out in front; the tab of an open drawer runs into it.
use super::chrome;
use super::frame::{Frame, Shown};
use super::registry::{listed, names, notebook_color};
use super::shown;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};
use note_page::style;
use ui_kit::{Icon, Tab};

/// The spine's width, and how far down its tabs start.
pub(super) const WIDTH: f32 = 40.;
pub(super) const TOP: f32 = 44.;
/// The face the tabs' names are drawn in.
pub(super) const FONT: &[u8] = note_page::SANS_MEDIUM;

impl Frame {
    /// The binder's tabs, top to bottom: the cover, then the notebooks.
    pub(super) fn tabs(&self, window: &Window, cx: &mut Context<Self>) -> Vec<Tab> {
        let shown = self
            .drawer_shown(window)
            .then(|| self.drawer.root())
            .flatten();
        // The tab of the notebook the drawer shows runs into the drawer; the tab of what the page shows, into the
        // page; and the one under the pointer stands out over them.
        let page = self.context_notebook(cx);
        let hovered = self.drawer.hovered.clone();
        let weak = cx.weak_entity();
        let mut cover = Tab::new(
            "tab-home",
            "Home",
            (style::muted(), style::chip()),
            cx.listener(|f, _, window, cx| f.go_home(window, cx)),
            move |over, _, cx| {
                _ = weak.update(cx, |f, cx| {
                    f.drawer.over_cover = over;
                    cx.notify();
                })
            },
        );
        cover.icon = Some(Icon::House);
        cover.front = self.drawer.over_cover;
        cover.merged = matches!(self.shown, Shown::Dashboard(_));
        let mut tabs = vec![cover];
        let (names, home_dir) = (names(cx), shown::home());
        for root in listed(cx).iter() {
            let name = shown::notebook(root, &names, home_dir.as_deref());
            let (click, hover) = (root.clone(), root.clone());
            let weak = cx.weak_entity();
            let mut tab = Tab::new(
                format!("tab-{}", runtime::encode_path(root)),
                name,
                notebook_color(root, cx),
                cx.listener(move |f, _, window, cx| f.toggle_tab(&click, window, cx)),
                move |over, _, cx| {
                    let root = hover.clone();
                    _ = weak.update(cx, |f, cx| f.hover_tab(root, over, cx));
                },
            );
            let (menu, weak) = (root.clone(), cx.weak_entity());
            tab.on_menu = Some(std::rc::Rc::new(move |at, window, cx| {
                let root = menu.clone();
                _ = weak.update(cx, |f, cx| f.tab_menu(root, at, window, cx));
            }));
            let is = |r: &Option<std::path::PathBuf>| r.as_deref() == Some(root.as_path());
            tab.front = is(&hovered);
            tab.joined = is(&shown);
            tab.merged = is(&page) && !tab.joined;
            tabs.push(tab);
        }
        // The last tab lists one more notebook.
        let mut add = Tab::new(
            "tab-add",
            "Add a notebook",
            (style::muted(), style::chip()),
            cx.listener(|f, _, window, cx| f.add_notebook(window, cx)),
            |_, _, _| {},
        );
        add.icon = Some(Icon::Plus);
        tabs.push(add);
        tabs
    }

    /// The spine's faint tint, as a binder's, so the page's own tab shows white against it. It lies under everything
    /// in the spine's column, the sheet a docked drawer's tab runs into among it.
    pub(super) fn spine_ground() -> AnyElement {
        let tint = ui_kit::solid(style::ink().opacity(0.035), style::paper());
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(px(WIDTH))
            .bg(tint)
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
                    (style::paper(), style::edge()),
                )),
        )
        .into_any_element()
    }
}
