//! How the drawer draws: its header, a part of the window's, over its tree. The sheet it lies on, with its tab, is
//! drawn by the binder.
use super::drawer::{DRAWER, INSET};
use super::frame::Frame;
use super::notebook_tree::NotebookTree;
use super::spine::{FONT, TOP, WIDTH};
use gpui::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement, Pixels, Styled,
    Window, canvas, div, prelude::FluentBuilder, px,
};
use note_page::style;
use ui_kit::{Button, Card, Icon};

/// How much of the page a floating drawer stretched across leaves showing, room for the window's buttons above it; and
/// how much a docked one leaves to the page.
const HINT: f32 = 132.;
const PAGE_ROOM: f32 = 360.;
/// The least a docked drawer is wide, and how narrow it is dragged before it leaves its dock.
const MIN_DOCKED: f32 = 200.;
const UNDOCK: f32 = 150.;
/// The least a floating drawer is wide, and how much of the window its edge reaches before it stretches across.
const MIN_FLOAT: f32 = 240.;
const STRETCH_AT: f32 = 0.6;

impl Frame {
    /// Show in the drawer the columns its `width` has room for.
    fn fit_drawer(&self, width: f32, cx: &mut Context<Self>) {
        if let Some(tree) = self.drawer.tree() {
            tree.update(cx, |t, cx| t.fit(width, cx));
        }
    }

    /// The docked divider moved: the drawer keeps its width, or, dragged narrow enough, leaves its dock and hides.
    fn docked_resized(&mut self, width: f32, cx: &mut Context<Self>) {
        if width < UNDOCK {
            (self.drawer.pinned, self.drawer.open) = (false, false);
            super::ui_state::update(|s| s.pinned = false, cx);
        } else {
            super::ui_state::update(|s| s.width = width, cx);
        }
        cx.notify();
    }

    /// The floating drawer's edge dragged to `x` across the window: it follows, and past most of the window it
    /// stretches across.
    fn drag_float(&mut self, x: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        let Some(area) = self.drawer.area.get() else {
            return;
        };
        let viewport = f32::from(window.viewport_size().width);
        let width = f32::from(x - area.left());
        let start = *self.drawer.drag_from.get_or_insert(self.drawer.float_width);
        self.drawer.expanded = width > viewport * STRETCH_AT;
        if self.drawer.expanded {
            // Brought back, it takes the width it had before this drag, not the one it passed on the way.
            self.drawer.float_width = start;
        }
        if !self.drawer.expanded {
            self.drawer.float_width = width.clamp(MIN_FLOAT, viewport * STRETCH_AT);
        }
        cx.notify();
    }

    fn let_float(&mut self, cx: &mut Context<Self>) {
        self.drawer.drag_from = None;
        let width = self.drawer.float_width;
        super::ui_state::update(|s| s.float_width = width, cx);
    }

    /// Stretch the floating drawer across the window, or bring it back to its width.
    pub(super) fn set_expanded(&mut self, expanded: bool, cx: &mut Context<Self>) {
        self.drawer.expanded = expanded;
        cx.notify();
    }

    /// The drawer's header, a part of the window's: Back and Forward and the note's name, where the page's header has
    /// them, then New note, New folder, the notebook's page, and the pin.
    fn drawer_header(
        &self,
        tree: &Entity<NotebookTree>,
        floating: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let quiet = ui_kit::Palette {
            ink: style::muted(),
            ..style::palette()
        };
        let root = tree.read(cx).root.clone();
        let page = Button::new("drawer-notebook", "", quiet)
            .icon(Icon::ListTree)
            .label("Notebook page")
            .on_click(cx.listener(|f, _, w, cx| f.show_notebook_page(w, cx)));
        let new = |id: &'static str, icon, label: &'static str, folder: bool| {
            let (tree, root) = (tree.clone(), root.clone());
            Button::new(id, "", quiet)
                .icon(icon)
                .label(label)
                .on_click(move |_, _, cx| {
                    let root = root.clone();
                    tree.update(cx, |t, cx| match folder {
                        true => t.new_folder(root, cx),
                        false => t.new_note(root, cx),
                    })
                })
        };
        // Floating, it stretches across the window and back; docked, its divider widens it.
        let expanded = self.drawer.expanded;
        let stretch = Button::new("drawer-stretch", "", quiet)
            .icon(if expanded {
                Icon::Minimize
            } else {
                Icon::Maximize
            })
            .label(if expanded { "Narrow" } else { "Stretch across" })
            .on_click(cx.listener(move |f, _, _, cx| f.set_expanded(!expanded, cx)));
        let page = match floating {
            true => stretch,
            false => page,
        };
        let pin = Button::new("drawer-pin", "", quiet)
            .icon(Icon::PanelLeft)
            .label("Keep beside the note")
            .on(self.drawer.pinned)
            .on_click(cx.listener(|f, _, w, cx| f.toggle_pin(w, cx)));
        // Back and Forward land where the page's header has them: the card's inset and border move them, the padding
        // and height move them back.
        let (pad, height) = match floating {
            true => (8., f32::from(super::chrome::HEADER_HEIGHT) - 2. * INSET),
            false => (8., f32::from(super::chrome::HEADER_HEIGHT)),
        };
        self.header_keys(div(), cx)
            .flex_none()
            .pl(px(pad))
            .h(px(height))
            .flex()
            .items_center()
            .gap(px(2.))
            .child(self.steps(cx))
            // The note's name, where the page's header has it: its tab names the notebook.
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .ml(px(6.))
                    .overflow_hidden()
                    .flex()
                    .child(self.title(true, cx)),
            )
            .child(new("drawer-new-note", Icon::Plus, "New note", false))
            .child(new(
                "drawer-new-folder",
                Icon::FolderPlus,
                "New folder",
                true,
            ))
            .child(page)
            .child(pin)
    }

    /// The filter, and the switch between the list and the tree.
    fn drawer_tools(
        &self,
        tree: &Entity<NotebookTree>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = style::palette();
        let (filter, is_tree) = {
            let t = tree.read(cx);
            (t.filter.clone(), t.tree())
        };
        let view = |id: &'static str, icon, name: &'static str, to: bool| {
            let tree = tree.clone();
            Button::new(id, "", p)
                .icon(icon)
                .label(name)
                .on(is_tree == to)
                .on_click(move |_, _, cx| tree.update(cx, |t, cx| t.set_tree(to, cx)))
        };
        let views = ui_kit::Segmented::new("drawer-view", "View", p)
            .tabs()
            .item(view("drawer-view-list", Icon::List, "List", false))
            .item(view(
                "drawer-view-tree",
                Icon::ListTree,
                "Tree, by folder",
                true,
            ));
        div()
            .flex_none()
            .h(px(32.))
            .px(px(4.))
            .pb(px(4.))
            .flex()
            .items_center()
            .gap(px(6.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(ui_kit::field(&filter, &p, window, cx)),
            )
            .child(div().flex_none().w(px(64.)).child(views))
    }

    /// The drawer: its header over its tree, coming in from below or above as the notebook shown changes.
    pub(super) fn drawer_panel(
        &self,
        floating: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let tree = self.drawer.tree()?;
        let t = tree.read(cx);
        let id = format!("drawer-tree-{}", runtime::encode_path(&t.root));
        let error = t.error.clone().map(|e| {
            div()
                .flex_none()
                .px(px(8.))
                .pb(px(4.))
                .text_size(px(12.))
                .text_color(style::warn())
                .child(e)
        });
        let body = ui_kit::motion::enter(id, self.drawer.rise, tree.clone(), cx);
        let panel = div()
            .key_context(DRAWER)
            .track_focus(&self.drawer.focus)
            .on_action(cx.listener(|f, _: &super::CloseDrawer, w, cx| f.close_drawer(w, cx)))
            .size_full()
            .flex()
            .flex_col()
            .px(px(4.))
            .pb(px(8.))
            .font_family(style::SANS)
            .text_size(px(13.))
            .child(self.drawer_header(&tree, floating, cx))
            .child(self.drawer_tools(&tree, window, cx))
            .children(error)
            .child(div().flex_1().min_h_0().overflow_hidden().child(body));
        let area = self.drawer.area.clone();
        let mark = canvas(move |b, _, _| area.set(Some(b)), |_, _, _, _| {});
        let weak = cx.weak_entity();
        Some(
            ui_kit::hover_zone("drawer", move |over, window, cx| {
                _ = weak.update(cx, |f, cx| f.hover_drawer(over, window, cx));
            })
            .size_full()
            .relative()
            .child(mark.absolute().size_full())
            .child(panel)
            .into_any_element(),
        )
    }

    /// The window under its frame: the spine, then the page with its header, and the drawer docked beside the page
    /// or floating over it, lying on a sheet that its tab runs into.
    pub(super) fn columns(
        &self,
        body: AnyElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Back and Forward sit at one place: in the page's header, or in the drawer's when it is over or beside it.
        let docks = self.docks(window);
        let floats = self.drawer_shown(window) && !docks;
        let presence = ui_kit::motion::presence("drawer", floats, window, cx);
        let card = !docks && presence > 0.001;
        let tabs = self.tabs(window, cx);
        let places = ui_kit::binder::layout(&tabs, FONT, TOP);
        let joined = tabs.iter().zip(&places).find(|(t, _)| t.joined);
        let joined = joined.map(|(t, p)| (t.clone(), *p));
        let content = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(self.header(!docks && !card, card, cx))
            .child(div().flex_1().min_h_0().child(body));
        let colors = (style::paper(), style::edge());
        let mut under = None;
        let viewport = f32::from(window.viewport_size().width);
        let main = match docks
            .then(|| self.drawer_panel(false, window, cx))
            .flatten()
        {
            Some(panel) => {
                let kept = super::ui_state::get(cx).width;
                let split = &self.drawer.split;
                let width = split
                    .read(cx)
                    .sizes()
                    .first()
                    .map_or(kept, |w| f32::from(*w));
                self.fit_drawer(width, cx);
                let card = Card {
                    left: WIDTH,
                    top: 0.,
                    width,
                    bottom: 0.,
                    right: None,
                };
                under = Some(ui_kit::sheet(joined.clone(), card, false, colors, FONT));
                let weak = cx.weak_entity();
                // The divider drags short of the page's room, and far enough left that the drawer leaves its dock.
                let most = (viewport - WIDTH - PAGE_ROOM).max(MIN_DOCKED);
                ui_kit::split("drawer-split", split, panel, content, style::palette())
                    .width(kept, UNDOCK - 40., most)
                    .on_resize(move |w, cx| _ = weak.update(cx, |f, cx| f.docked_resized(w, cx)))
                    .into_any_element()
            }
            None => content.into_any_element(),
        };
        let expanded = self.drawer.expanded;
        let float = self.drawer.float_width;
        let across = viewport - WIDTH - HINT;
        if floats {
            self.fit_drawer(if expanded { across } else { float }, cx);
        }
        let over = card
            .then(|| self.drawer_panel(true, window, cx))
            .flatten()
            .map(|panel| {
                let card = Card {
                    left: WIDTH,
                    top: INSET,
                    width: float,
                    bottom: INSET,
                    right: expanded.then_some(HINT),
                };
                let sheet = ui_kit::sheet(joined.filter(|_| floats), card, true, colors, FONT);
                let (moved, let_go) = (cx.weak_entity(), cx.weak_entity());
                let grip = ui_kit::grip(
                    "drawer-grip",
                    move |x, window, cx| _ = moved.update(cx, |f, cx| f.drag_float(x, window, cx)),
                    move |_, cx| _ = let_go.update(cx, |f, cx| f.let_float(cx)),
                )
                .absolute()
                .top(px(INSET))
                .bottom(px(INSET))
                .w(px(8.))
                .when(expanded, |g| g.right(px(HINT - 4.)))
                .when(!expanded, |g| g.left(px(WIDTH + float - 4.)));
                // Stretched across, the strip of page left showing brings it back.
                let back = expanded.then(|| {
                    let weak = cx.weak_entity();
                    ui_kit::catch("drawer-back", move |_, cx| {
                        _ = weak.update(cx, |f, cx| f.set_expanded(false, cx))
                    })
                    .absolute()
                    .top(super::chrome::HEADER_HEIGHT)
                    .bottom_0()
                    .right_0()
                    .w(px(HINT))
                });
                div()
                    .absolute()
                    .size_full()
                    .opacity(presence)
                    .child(sheet.content(panel))
                    .child(grip)
                    .children(back)
            });
        div()
            .size_full()
            .relative()
            .flex()
            .child(Self::spine_ground())
            .children(under)
            .child(self.spine(tabs))
            .child(div().flex_1().min_w_0().h_full().flex().child(main))
            .children(over)
            .into_any_element()
    }
}
