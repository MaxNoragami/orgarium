//! The spine: the rail down the window's left, on every screen. Home at its top, then a tab in each listed notebook's
//! colour, which opens the notebook's drawer.
use super::chrome;
use super::frame::Frame;
use super::header::{Control, home_about};
use super::registry::{listed, names, notebook_color};
use super::shown;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};
use note_page::style;
use ui_kit::Icon;

/// The spine's width.
pub(super) const WIDTH: f32 = 40.;

impl Frame {
    /// Home, at the header's left, above the spine.
    pub(super) fn home_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let home = self
            .control(Control::Home, Icon::House, "Home")
            .about(home_about())
            .on_click(cx.listener(|f, _, window, cx| f.go_home(window, cx)));
        div()
            .flex_none()
            .w(px(WIDTH))
            .ml(px(-12.))
            .flex()
            .justify_center()
            .child(home)
    }

    pub(super) fn spine(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let open = self
            .drawer_shown(window)
            .then(|| self.drawer.root(cx))
            .flatten();
        let active = open.or_else(|| self.context_notebook(cx));
        let (names, home_dir) = (names(cx), shown::home());
        let roots = listed(cx);
        let mut tabs = Vec::new();
        for root in roots.iter() {
            let name = shown::notebook(root, &names, home_dir.as_deref());
            let id = format!("tab-{}", runtime::encode_path(root));
            let (click, hover) = (root.clone(), root.clone());
            let weak = cx.weak_entity();
            let folder = shown::folder(root, home_dir.as_deref());
            let tab = ui_kit::binder_tab(
                id.clone(),
                name.clone(),
                notebook_color(root, cx),
                style::palette(),
            )
            .open(active.as_deref() == Some(root.as_path()))
            .font(note_page::SANS_MEDIUM)
            .about(format!("{name}: {folder}"))
            .on_click(cx.listener(move |f, _, window, cx| f.toggle_tab(&click, window, cx)));
            let zone = ui_kit::hover_zone(id, move |over, window, cx| {
                let root = hover.clone();
                _ = weak.update(cx, |f, cx| f.hover_tab(root, over, window, cx));
            });
            // Tabs stand at the spine's edge, toward the page, and the open one over its line.
            tabs.push(zone.w_full().flex().justify_end().mr(px(-1.)).child(tab));
        }
        let keys = self.header_keys(div(), cx);
        keys.flex_none()
            .w(px(WIDTH))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(6.))
            .border_r_1()
            .border_color(style::edge())
            .pt(px(8.))
            .children(tabs)
            .child(chrome::drag_area().w_full())
            .into_any_element()
    }
}
