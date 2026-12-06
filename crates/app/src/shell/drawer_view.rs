//! How the drawer draws: its header, a part of the window's, over its tree. The sheet it lies on, with its tab, is
//! drawn by the binder.
use super::drawer::{DRAWER, INSET};
use super::frame::Frame;
use super::notebook_tree::NotebookTree;
use super::spine::{FONT, TOP, WIDTH};
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Pixels, Styled, Window, canvas, div, px,
};
use note_page::style;
use ui_kit::{Button, Card, Icon};

/// How much room a drawer leaves the page: widened past it, either way, it gives way to the notebook's page.
const PAGE_ROOM: f32 = 360.;
/// How narrow a docked drawer is dragged before it floats, and the least a floating one is wide.
const UNDOCK: f32 = 200.;
const MIN_FLOAT: f32 = 240.;
/// How far short of the window's edge a drawer's edge can be dragged.
const MARGIN: f32 = 80.;

impl Frame {
    /// Show in the drawer the columns its `width` has room for.
    fn fit_drawer(&self, width: f32, cx: &mut Context<Self>) {
        if let Some(tree) = self.drawer.tree() {
            tree.update(cx, |t, cx| t.fit(width, cx));
        }
    }

    /// How wide a drawer can be before it gives way to the notebook's page.
    fn page_at(window: &Window) -> f32 {
        f32::from(window.viewport_size().width) - WIDTH - PAGE_ROOM
    }

    /// The docked divider was let go at `width`: dragged far left, the drawer floats; far right, the notebook's page
    /// takes the window; else it keeps the width.
    pub(super) fn docked_resized(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if width < UNDOCK {
            return self.set_pinned(false, window, cx);
        }
        if width > Self::page_at(window) {
            self.drawer.split = cx.new(|_| ui_kit::SplitState::default());
            if let Some(root) = self.drawer.root() {
                self.show_notebook_page(root, window, cx);
            }
            return;
        }
        super::ui_state::update(|s| s.width = width, cx);
        cx.notify();
    }

    /// The floating drawer's edge dragged to `x` across the window: it follows, and says when letting go would give
    /// way to the notebook's page.
    pub(super) fn drag_float(&mut self, x: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        let Some(area) = self.drawer.area.get() else {
            return;
        };
        let most = f32::from(window.viewport_size().width) - WIDTH - MARGIN;
        let width = f32::from(x - area.left()).clamp(MIN_FLOAT, most.max(MIN_FLOAT));
        self.drawer.drag_from.get_or_insert(self.drawer.float_width);
        self.drawer.float_width = width;
        self.drawer.beyond = width > Self::page_at(window);
        cx.notify();
    }

    /// The floating drawer's edge let go: past the page's room, the notebook's page takes the window and the drawer
    /// keeps the width it had; else it keeps the new one.
    pub(super) fn let_float(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let from = self.drawer.drag_from.take();
        if std::mem::take(&mut self.drawer.beyond) {
            self.drawer.float_width = from.unwrap_or(self.drawer.float_width);
            if let Some(root) = self.drawer.root() {
                self.show_notebook_page(root, window, cx);
            }
            return;
        }
        let width = self.drawer.float_width;
        super::ui_state::update(|s| s.float_width = width, cx);
        cx.notify();
    }

    /// The drawer's header, a part of the window's: the sidebar button, Back and Forward, and the note's name, where
    /// the page's header has them, then the notebook's page and the pin.
    fn drawer_header(&self, floating: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let quiet = ui_kit::Palette {
            ink: style::muted(),
            ..style::palette()
        };
        let page = Button::new("drawer-notebook", "", quiet)
            .icon(Icon::ListTree)
            .label("Notebook page")
            .on_click(cx.listener(|f, _, w, cx| {
                if let Some(root) = f.drawer.root() {
                    f.show_notebook_page(root, w, cx)
                }
            }));
        let pin = Button::new("drawer-pin", "", quiet)
            .icon(Icon::Pin)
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
            .overflow_hidden()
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
            .child(page)
            .child(pin)
    }

    /// The filter, the switch between the list and the tree, and New note and New folder.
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
        let root = tree.read(cx).root.clone();
        let new = |id: &'static str, icon, label: &'static str, folder: bool| {
            let (tree, root) = (tree.clone(), root.clone());
            Button::new(id, "", p)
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
            .gap(px(4.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(ui_kit::field(&filter, &p, window, cx)),
            )
            .child(div().flex_none().w(px(64.)).child(views))
            .child(new("drawer-new-note", Icon::Plus, "New note", false))
            .child(new(
                "drawer-new-folder",
                Icon::FolderPlus,
                "New folder",
                true,
            ))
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
            .child(self.drawer_header(floating, cx))
            .child(self.drawer_tools(&tree, window, cx))
            .children(error)
            .child(div().flex_1().min_h_0().overflow_hidden().child(body));
        let area = self.drawer.area.clone();
        let mark = canvas(move |b, _, _| area.set(Some(b)), |_, _, _, _| {});
        let hint = self.drawer.beyond.then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(style::paper().opacity(0.85))
                .text_color(style::muted())
                .child("Let go to open the notebook's page")
        });
        Some(
            div()
                .size_full()
                .relative()
                .child(mark.absolute().size_full())
                .child(panel)
                .children(hint)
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
                };
                under = Some(ui_kit::sheet(joined.clone(), card, false, colors, FONT));
                let weak = cx.weak_entity();
                // The divider drags far enough either way to float the drawer, or to give way to the notebook's page.
                let most = (viewport - WIDTH - MARGIN).max(UNDOCK);
                ui_kit::split("drawer-split", split, panel, content, style::palette())
                    .width(kept, UNDOCK - 80., most)
                    .on_resize(move |w, window, cx| {
                        _ = weak.update(cx, |f, cx| f.docked_resized(w, window, cx))
                    })
                    .into_any_element()
            }
            None => content.into_any_element(),
        };
        let float = self.drawer.float_width;
        if floats {
            self.fit_drawer(float, cx);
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
                };
                let sheet = ui_kit::sheet(joined.filter(|_| floats), card, true, colors, FONT);
                let (moved, let_go) = (cx.weak_entity(), cx.weak_entity());
                let grip = ui_kit::grip(
                    "drawer-grip",
                    move |x, window, cx| _ = moved.update(cx, |f, cx| f.drag_float(x, window, cx)),
                    move |window, cx| _ = let_go.update(cx, |f, cx| f.let_float(window, cx)),
                )
                .absolute()
                .top(px(INSET))
                .bottom(px(INSET))
                .w(px(8.))
                .left(px(WIDTH + float - 4.));
                div()
                    .absolute()
                    .size_full()
                    .opacity(presence)
                    .child(sheet.content(panel))
                    .child(grip)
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
