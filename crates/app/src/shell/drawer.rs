//! The drawer: a notebook's tree beside the spine, full height, with a header of its own. It floats over the page as
//! an outlined card, opened from a notebook's tab or by its key, and closes once used; pinned, it docks beside a
//! note, flat. With the drawer shown, the pointer on another tab previews that notebook in it.
use super::frame::{Frame, Move, Shown};
use super::history::{Listing, Screen};
use super::notebook_tree::{NotebookEvent, NotebookTree};
use super::registry::{listed, names};
use super::shown;
use super::ui_state;
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Pixels, Styled, Subscription, Task, Window, canvas, div, px,
};
use note_page::style;
use notebook::Scope;
use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use ui_kit::{Button, Icon};

/// Narrower than this, a window docks no drawer: a pinned one waits to be called, and floats.
const MIN_WINDOW: f32 = 640.;
/// The floating drawer's width, and its inset from the window's edges.
pub(super) const WIDTH: f32 = 280.;
pub(super) const INSET: f32 = 4.;
/// How long the pointer rests on a tab before a closed drawer opens, and before an open one shows another notebook
/// or goes back.
const REST: Duration = Duration::from_millis(300);
const GLANCE: Duration = Duration::from_millis(100);
/// How far the tree rises or falls as the drawer moves to another notebook.
const RISE: f32 = 14.;
/// Key context of the drawer.
pub const DRAWER: &str = "Drawer";

/// The drawer of a window.
pub(super) struct Drawer {
    trees: HashMap<PathBuf, Entity<NotebookTree>>,
    /// The notebook it opened on, or the one of what the window shows.
    pub chosen: Option<PathBuf>,
    /// Another notebook shown while the pointer is on its tab.
    pub preview: Option<PathBuf>,
    pub open: bool,
    pub pinned: bool,
    /// Opened by the pointer resting on a tab: it closes as the pointer leaves, and the keys stay where they were.
    pub peeking: bool,
    /// The tab under the pointer, which stands out in place of the open one.
    pub hovered: Option<PathBuf>,
    /// Where the drawer was last drawn, to tell whether the pointer is on it: the drawer moves between floating and
    /// docked under a still pointer, so its own enter and leave cannot be trusted to pair up.
    area: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Which way the tree comes in when the notebook shown changes: from below, or from above if negative.
    pub rise: f32,
    pub focus: FocusHandle,
    pub split: Entity<ui_kit::SplitState>,
    hover: Option<Task<()>>,
    _events: Vec<Subscription>,
}

impl Drawer {
    pub(super) fn new(cx: &mut Context<Frame>) -> Self {
        Drawer {
            trees: HashMap::new(),
            chosen: None,
            preview: None,
            open: false,
            pinned: ui_state::get(cx).pinned,
            peeking: false,
            hovered: None,
            area: Rc::default(),
            rise: RISE,
            focus: cx.focus_handle(),
            split: cx.new(|_| ui_kit::SplitState::default()),
            hover: None,
            _events: Vec::new(),
        }
    }

    /// The notebook the drawer shows now.
    pub(super) fn root(&self) -> Option<PathBuf> {
        self.preview.clone().or_else(|| self.chosen.clone())
    }

    /// The tree the drawer shows now.
    pub(super) fn tree(&self) -> Option<Entity<NotebookTree>> {
        self.trees.get(&self.root()?).cloned()
    }
}

impl Frame {
    /// The notebook of what the window shows: the note's, or the page's.
    pub(super) fn context_notebook(&self, cx: &App) -> Option<PathBuf> {
        match &self.shown {
            Shown::Note(shell) => match shell.read(cx).notebook.read(cx).scope() {
                Scope::Folder(root) => Some(root.clone()),
                Scope::Loose(_) => None,
            },
            Shown::Notebook(page) => Some(page.read(cx).root.clone()),
            Shown::Dashboard(_) => None,
        }
    }

    /// After a move: the drawer shows the notebook of what the window shows, with its note selected, and a floating
    /// drawer closes, its work done.
    pub(super) fn sync_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.docks(window) {
            (self.drawer.open, self.drawer.peeking) = (false, false);
        }
        self.drawer.preview = None;
        if let Some(root) = self.context_notebook(cx) {
            self.choose(&root, window, cx);
        }
        if let (Some(tree), Shown::Note(shell)) = (self.drawer.tree(), &self.shown) {
            let path = shell.read(cx).path.as_path().to_path_buf();
            tree.update(cx, |t, cx| t.reveal_note(&path, cx));
        }
    }

    /// The tree of the notebook at `root`, made the first time the drawer shows it.
    fn tree_of(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer.trees.contains_key(root) {
            return;
        }
        let tree = cx.new(|cx| NotebookTree::side(root.to_path_buf(), window, cx));
        if self.drawer._events.is_empty() {
            let focus = self.drawer.focus.clone();
            let left =
                cx.on_focus_out(&focus, window, |f, _, window, cx| f.drawer_left(window, cx));
            self.drawer._events.push(left);
        }
        self.drawer
            ._events
            .push(cx.subscribe_in(&tree, window, Self::on_drawer));
        self.drawer.trees.insert(root.to_path_buf(), tree);
    }

    /// Show the notebook at `root` in the drawer from now on.
    fn choose(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.tree_of(root, window, cx);
        self.show_in_drawer(root, false, cx);
    }

    /// Show `root` in the drawer, as a preview or as its own, rising or falling as its tab is below or above.
    fn show_in_drawer(&mut self, root: &Path, preview: bool, cx: &App) {
        let before = self.drawer.root();
        if before.as_deref() != Some(root) {
            let roots = listed(cx);
            let at = |r: Option<&Path>| r.and_then(|r| roots.iter().position(|x| x == r));
            let below = at(Some(root)) >= at(before.as_deref());
            self.drawer.rise = if below { RISE } else { -RISE };
        }
        let chosen = self.drawer.chosen.as_deref() == Some(root);
        match preview && !chosen {
            true => self.drawer.preview = Some(root.to_path_buf()),
            false => {
                self.drawer.preview = None;
                self.drawer.chosen = Some(root.to_path_buf());
            }
        }
    }

    fn on_drawer(
        &mut self,
        _: &Entity<NotebookTree>,
        event: &NotebookEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let NotebookEvent::Open(path) = event;
        match self.shell().cloned() {
            Some(shell) => shell.update(cx, |s, cx| s.open(path.clone(), window, cx)),
            None => self.open_note(path.clone(), window, cx),
        }
    }

    /// The keys left a floating drawer for the page: it closes, unless its menu or a name typed in it has them.
    fn drawer_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let busy = self.drawer.tree().is_some_and(|t| {
            let t = t.read(cx);
            t.menu.is_some() || t.list.read(cx).editing().is_some()
        });
        if !busy && !self.drawer.peeking && !self.docks(window) {
            self.drawer.open = false;
            cx.notify();
        }
    }

    /// Whether the drawer is docked beside the page: pinned, beside a note, in a window wide enough.
    pub(super) fn docks(&self, window: &Window) -> bool {
        self.drawer.pinned
            && matches!(self.shown, Shown::Note(_))
            && self.drawer.tree().is_some()
            && window.viewport_size().width >= px(MIN_WINDOW)
    }

    /// Whether the drawer is shown now, docked or floating.
    pub(super) fn drawer_shown(&self, window: &Window) -> bool {
        self.drawer.tree().is_some() && (self.drawer.open || self.docks(window))
    }

    /// A click on the tab of `root`: the drawer shows that notebook, with the keys; a floating one showing it already
    /// closes.
    pub(super) fn toggle_tab(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let showing = self.drawer.chosen.as_deref() == Some(root) && self.drawer.preview.is_none();
        let floating = self.drawer_shown(window) && !self.docks(window);
        if showing && floating && !self.drawer.peeking {
            return self.close_drawer(window, cx);
        }
        self.choose(root, window, cx);
        self.open_drawer(window, cx);
    }

    /// The drawer's key: open it on the notebook of what the window shows, or close it.
    pub(super) fn toggle_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer_shown(window) && !self.drawer.peeking {
            return self.close_drawer(window, cx);
        }
        if let Some(root) = self
            .context_notebook(cx)
            .or_else(|| self.drawer.chosen.clone())
        {
            self.choose(&root, window, cx);
        }
        self.open_drawer(window, cx);
    }

    fn open_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tree) = self.drawer.tree() else {
            return;
        };
        self.drawer.open = !self.docks(window);
        (self.drawer.peeking, self.drawer.hover) = (false, None);
        NotebookTree::focus(&tree, window, cx);
        cx.notify();
    }

    pub(super) fn close_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_keys = self.drawer.focus.contains_focused(window, cx);
        if self.docks(window) {
            self.drawer.pinned = false;
            ui_state::update(|s| s.pinned = false, cx);
        }
        let d = &mut self.drawer;
        (d.open, d.peeking, d.hover, d.preview) = (false, false, None, None);
        if had_keys {
            self.focus_page(window, cx);
        }
        cx.notify();
    }

    /// Dock the drawer beside notes from now on, or let it float.
    fn toggle_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pinned = !self.drawer.pinned;
        if !pinned {
            self.close_drawer(window, cx);
        }
        self.drawer.pinned = pinned;
        ui_state::update(|s| s.pinned = pinned, cx);
        // Docked, it shows for the pin; in a narrow window it waits to be called, as a floating one does.
        self.drawer.open = false;
        cx.notify();
    }

    /// The pointer came onto the tab of `root`, or left it. The tab stands out at once. A drawer shown moves to that
    /// notebook after a glance, and a closed one opens on it after a rest, without the keys; once the pointer is
    /// away from the tabs and the drawer, a preview goes back and a drawer opened that way closes.
    pub(super) fn hover_tab(
        &mut self,
        root: PathBuf,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match over {
            true => self.drawer.hovered = Some(root.clone()),
            false if self.drawer.hovered.as_ref() == Some(&root) => self.drawer.hovered = None,
            // One move leaves a tab and comes onto the next in either order: leaving this one must not undo that.
            false => return,
        }
        cx.notify();
        let shown = self.drawer_shown(window);
        let wait = if shown { GLANCE } else { REST };
        self.drawer.hover = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |f, window, cx| f.hover_settled(root, over, window, cx));
        }));
    }

    fn hover_settled(
        &mut self,
        root: PathBuf,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if over {
            self.tree_of(&root, window, cx);
            if !self.drawer_shown(window) {
                (self.drawer.open, self.drawer.peeking) = (true, true);
            }
            self.show_in_drawer(&root, true, cx);
        } else if self.drawer.hovered.is_none() && !self.pointer_on_drawer(window) {
            if self.drawer.peeking {
                return self.close_drawer(window, cx);
            }
            self.drawer.preview = None;
        }
        cx.notify();
    }

    fn pointer_on_drawer(&self, window: &Window) -> bool {
        let at = window.mouse_position();
        self.drawer_shown(window) && self.drawer.area.get().is_some_and(|b| b.contains(&at))
    }

    /// The pointer came onto the drawer, which then stays as it is, or left it.
    fn hover_drawer(&mut self, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        match over {
            true => self.drawer.hover = None,
            false => self.hover_tab(PathBuf::new(), false, window, cx),
        }
    }

    /// The notebook's page, as a tree, in place of what the window shows.
    fn show_notebook_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.drawer.root() else {
            return;
        };
        self.close_drawer(window, cx);
        let listing = Listing {
            root,
            tree: true,
            ..Listing::default()
        };
        self.go(Screen::Notebook(listing), Move::New, window, cx);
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
        let notebook = shown::notebook(&root, &names(cx), shown::home().as_deref());
        let page = Button::new("drawer-notebook", "", quiet)
            .icon(Icon::ListTree)
            .label(format!("{notebook}'s page"))
            .about(format!("Open {notebook}'s page"))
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
        let pin = Button::new("drawer-pin", "", quiet)
            .icon(Icon::PanelLeft)
            .label("Keep beside the note")
            .on(self.drawer.pinned)
            .on_click(cx.listener(|f, _, w, cx| f.toggle_pin(w, cx)));
        // Back and Forward land where the page's header has them: the card's inset and border move them, the padding
        // and height move them back.
        let (pad, height) = match floating {
            true => (
                3.,
                f32::from(super::chrome::HEADER_HEIGHT) - 2. * (INSET + 1.),
            ),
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

    /// The drawer: its header over its tree, coming in from below or above as the notebook shown changes.
    pub(super) fn drawer_panel(
        &self,
        floating: bool,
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
}

/// The floating drawer: an outlined card over the page, inset from the window's edges, fading and sliding in and out
/// as `presence` goes from 0 to 1 and back.
pub(super) fn floating(panel: AnyElement, presence: f32) -> AnyElement {
    let shadow = gpui::BoxShadow {
        color: gpui::hsla(0., 0., 0., 0.12),
        offset: gpui::point(px(0.), px(6.)),
        blur_radius: px(20.),
        spread_radius: px(0.),
        inset: false,
    };
    let card = div()
        .size_full()
        .occlude()
        .bg(style::paper())
        .rounded(px(10.))
        .border_1()
        .border_color(style::edge())
        .shadow(vec![shadow])
        .overflow_hidden()
        .child(panel);
    div()
        .absolute()
        .top(px(INSET))
        .bottom(px(INSET))
        .left(px(super::spine::WIDTH + INSET - 12. * (1. - presence)))
        .w(px(WIDTH))
        .opacity(presence)
        .child(card)
        .into_any_element()
}
