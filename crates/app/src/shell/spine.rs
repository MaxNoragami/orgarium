//! The spine: the binder down the window's left, full height, on every screen. Its header holds the mark button
//! (opens About); the rest of the header drags the window. Below, the binder's tabs: Home as its cover, the Inbox,
//! then each notebook's in its colour, then a tab that adds a notebook. The open tab, or the one under the pointer,
//! stands out in front; the tab of an open drawer runs into it.
use super::chrome;
use super::frame::Frame;
use super::registry::names;
use super::shown;
use super::tabs;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use note_page::style;
use ui_kit::Icon;

/// The spine's width, and how far down its tabs start.
pub(super) const WIDTH: f32 = 40.;
pub(super) const TOP: f32 = 44.;
/// The face the tabs' names are drawn in.
pub(super) const FONT: &[u8] = note_page::SANS_MEDIUM;
/// Element id of the mark button.
pub(super) const MARK: &str = "mark";

impl Frame {
    /// The binder's tabs, top to bottom: the spine's, then one that adds a notebook.
    pub(super) fn tabs(&self, window: &Window, cx: &mut Context<Self>) -> Vec<ui_kit::Tab> {
        // The tab of the book the drawer shows runs into the drawer; the tab of what the page shows, into the page;
        // and the one under the pointer stands out over them.
        let shown = self
            .drawer_shown(window)
            .then(|| self.drawer.chosen.clone());
        let page = self.lit(cx);
        let hovered = self.drawer.hovered.clone();
        let (names, home_dir) = (names(cx), shown::home());
        let spine = tabs::spine(cx);
        let mut drawn: Vec<ui_kit::Tab> = spine
            .iter()
            .map(|tab| {
                let quiet = (style::muted(), style::chip());
                let (name, tint, id, icon) = match tab.key() {
                    tabs::Key::Home => (
                        "Home".to_owned(),
                        quiet,
                        "tab-home".to_owned(),
                        Some(Icon::House),
                    ),
                    tabs::Key::Inbox => (
                        "Inbox".to_owned(),
                        quiet,
                        "tab-inbox".to_owned(),
                        Some(Icon::Inbox),
                    ),
                    key => {
                        let root = key.root().unwrap_or_else(|| std::path::Path::new(""));
                        (
                            shown::notebook(root, &names, home_dir.as_deref()),
                            tab.theme(&spine).tab(),
                            format!("tab-{}", runtime::encode_path(root)),
                            None,
                        )
                    }
                };
                let key = tab.key();
                let (click, hover, weak) = (key.clone(), key.clone(), cx.weak_entity());
                let mut drawn = ui_kit::Tab::new(
                    id,
                    name,
                    tint,
                    cx.listener(move |f, _, window, cx| f.toggle_tab(&click, window, cx)),
                    move |over, _, cx| {
                        let tab = hover.clone();
                        _ = weak.update(cx, |f, cx| f.hover_tab(tab, over, cx));
                    },
                );
                drawn.icon = icon;
                if *key != tabs::Key::Home {
                    let (menu, weak) = (key.clone(), cx.weak_entity());
                    drawn.on_menu = Some(std::rc::Rc::new(move |at, window, cx| {
                        let tab = menu.clone();
                        _ = weak.update(cx, |f, cx| f.tab_menu(tab, at, window, cx));
                    }));
                }
                drawn.front = hovered.as_ref() == Some(key);
                drawn.joined = shown.as_ref() == Some(key);
                drawn.merged = page == *key && !drawn.joined;
                drawn
            })
            .collect();
        // The last tab lists one more notebook.
        let weak = cx.weak_entity();
        let mut add = ui_kit::Tab::new(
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
        drawn.push(add);
        drawn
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
    pub(super) fn spine(&self, tabs: Vec<ui_kit::Tab>, cx: &mut Context<Self>) -> AnyElement {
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

    /// The mark button: muted at rest, accent and ink on hover. Opens the About card.
    fn mark(&self, cx: &mut Context<Self>) -> ui_kit::Button {
        let pal = ui_kit::Palette {
            ink: style::muted(),
            ..style::palette()
        };
        let quiet = crate::banner::mark(18., style::muted(), style::muted());
        let lit = crate::banner::mark(18., style::accent(), style::ink());
        ui_kit::Button::new(MARK, "", pal)
            .label("About Orgarium")
            .about("About Orgarium")
            .body(quiet)
            .lit(lit)
            .size(px(28.))
            .on_click(cx.listener(|f, _, window, cx| f.open_about(window, cx)))
    }
}
