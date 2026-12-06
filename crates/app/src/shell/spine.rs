//! The spine: the rail down the window's left, full height, on every screen. Its own header holds Home; below, a
//! binder tab for each listed notebook, retracted against the window's edge. The open notebook's tab stands out with
//! its name, and a tab under the pointer stands out in its place.
use super::chrome;
use super::frame::Frame;
use super::header::{Control, home_about};
use super::registry::{listed, names, notebook_color};
use super::shown;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};
use note_page::style;
use ui_kit::Icon;

/// The spine's width, and a tab's when it stands out.
pub(super) const WIDTH: f32 = 40.;

impl Frame {
    pub(super) fn spine(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let home = self
            .control(Control::Home, Icon::House, "Home")
            .about(home_about())
            .on_click(cx.listener(|f, _, window, cx| f.go_home(window, cx)));
        let top = div()
            .flex_none()
            .h(chrome::HEADER_HEIGHT)
            .flex()
            .items_center()
            .justify_center()
            .child(home);
        let shown = self
            .drawer_shown(window)
            .then(|| self.drawer.root())
            .flatten();
        let open = shown.or_else(|| self.context_notebook(cx));
        let out = self.drawer.hovered.clone().or(open.clone());
        let (names, home_dir) = (names(cx), shown::home());
        let mut tabs = Vec::new();
        for root in listed(cx).iter() {
            let name = shown::notebook(root, &names, home_dir.as_deref());
            let id = format!("tab-{}", runtime::encode_path(root));
            let (click, hover) = (root.clone(), root.clone());
            let weak = cx.weak_entity();
            let folder = shown::folder(root, home_dir.as_deref());
            let color = notebook_color(root, cx);
            let tab = ui_kit::binder_tab(id.clone(), name.clone(), color, WIDTH, style::palette())
                .open(open.as_deref() == Some(root.as_path()))
                .expanded(out.as_deref() == Some(root.as_path()))
                .font(note_page::SANS_MEDIUM)
                .about(format!("{name}: {folder}"))
                .on_click(cx.listener(move |f, _, window, cx| f.toggle_tab(&click, window, cx)));
            let zone = ui_kit::hover_zone(id, move |over, window, cx| {
                let root = hover.clone();
                _ = weak.update(cx, |f, cx| f.hover_tab(root, over, window, cx));
            });
            tabs.push(zone.w_full().flex().child(tab));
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
            .child(top)
            .children(tabs)
            .child(chrome::drag_area().w_full())
            .into_any_element()
    }
}
