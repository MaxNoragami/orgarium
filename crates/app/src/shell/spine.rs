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

pub(super) const WIDTH: f32 = 40.;
pub(super) const TOP: f32 = 44.;
pub(super) const FONT: &[u8] = note_page::SANS_MEDIUM;
pub(super) const MARK: &str = "mark";

impl Frame {
    pub(super) fn tabs(&self, window: &Window, cx: &mut Context<Self>) -> Vec<ui_kit::Tab> {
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

    /// GPUI clips only to a rectangle, so round the left corners inside a floating window's frame.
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
