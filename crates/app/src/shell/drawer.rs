//! The drawer: a notebook's tree beside the spine, full height, with a header of its own.
//!
//! Unpinned, it floats over the page as an outlined card: the pointer on the spine or the sidebar button opens it,
//! and it goes once the pointer is away (`drawer_hover`). A click on another tab moves it to that notebook, and a
//! click on the tab of the one it shows opens that notebook's page.
//!
//! Pinned, by the sidebar button or Ctrl+\\, the notebook's view always shows: docked beside a note, or as the
//! notebook's page when no note shows. Then a click on a tab opens that notebook's page, and the pointer opens
//! nothing. Reaching a notebook's page pins. Its edge drags its width, and dragged far, into the page or out of the
//! dock (`drawer_drag`).
use super::drawer_drag::Drag;
use super::frame::{Frame, Move, Shown};
use super::history::{Listing, Screen};
use super::notebook_tree::{NotebookEvent, NotebookTree};
use super::registry::listed;
use super::ui_state;
use gpui::{Bounds, Context, Entity, FocusHandle, Pixels, Subscription, Task, Window, px};
use notebook::Scope;
use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Narrower than this, a window docks no drawer: a pinned one opens floating, with the keys.
const MIN_WINDOW: f32 = 640.;
/// The floating drawer's width at first, and its inset from the window's edges.
pub(super) const WIDTH: f32 = 280.;
pub(super) const INSET: f32 = 4.;
/// How far the tree rises or falls as the drawer moves to another notebook.
const RISE: f32 = 14.;
/// Key context of the drawer.
pub const DRAWER: &str = "Drawer";

/// Where something was last drawn.
pub(super) type Area = Rc<Cell<Option<Bounds<Pixels>>>>;

/// The drawer of a window.
pub(super) struct Drawer {
    trees: HashMap<PathBuf, Entity<NotebookTree>>,
    /// The notebook it shows: the one of what the window shows, or the one whose tab was clicked.
    pub chosen: Option<PathBuf>,
    /// Shown floating over the page.
    pub open: bool,
    /// Opened by the pointer or a tab: it goes once the pointer is away from the spine and the drawer.
    pub peeking: bool,
    /// The notebook's view always shows: docked beside a note, or as the notebook's page.
    pub pinned: bool,
    /// Its width floating and docked.
    pub float_width: f32,
    pub width: f32,
    /// Its edge is being dragged.
    pub drag: Option<Drag>,
    /// The tab under the pointer, which stands out.
    pub hovered: Option<PathBuf>,
    /// The pointer is on the binder's cover, which then stands out.
    pub over_cover: bool,
    /// Where the drawer, the spine, and the sidebar button were last drawn, to tell whether the pointer is on them:
    /// the drawer moves between floating and docked under a still pointer, so their own enter and leave cannot be
    /// trusted to pair up.
    pub area: Area,
    pub spine: Area,
    pub button: Area,
    pub(super) hover: Option<Task<()>>,
    /// Which way the tree comes in when the notebook shown changes: from below, or from above if negative.
    pub rise: f32,
    pub focus: FocusHandle,
    _events: Vec<Subscription>,
}

impl Drawer {
    pub(super) fn new(cx: &mut Context<Frame>) -> Self {
        let kept = ui_state::get(cx);
        Drawer {
            trees: HashMap::new(),
            chosen: None,
            open: false,
            peeking: false,
            pinned: kept.pinned,
            float_width: kept.float_width,
            width: kept.width,
            drag: None,
            hovered: None,
            over_cover: false,
            area: Rc::default(),
            spine: Rc::default(),
            button: Rc::default(),
            hover: None,
            rise: RISE,
            focus: cx.focus_handle(),
            _events: Vec::new(),
        }
    }

    /// The notebook the drawer shows now.
    pub(super) fn root(&self) -> Option<PathBuf> {
        self.chosen.clone()
    }

    /// The tree the drawer shows now.
    pub(super) fn tree(&self) -> Option<Entity<NotebookTree>> {
        self.trees.get(&self.root()?).cloned()
    }
}

impl Frame {
    /// The notebook of what the window shows: the note's, or the page's.
    pub(super) fn context_notebook(&self, cx: &gpui::App) -> Option<PathBuf> {
        match &self.shown {
            Shown::Note(shell) => match shell.read(cx).notebook.read(cx).scope() {
                Scope::Folder(root) => Some(root.clone()),
                Scope::Loose(_) => None,
            },
            Shown::Notebook(page) => Some(page.read(cx).root.clone()),
            Shown::Dashboard(_) => None,
        }
    }

    /// The notebook the drawer opens on: the one of what the window shows, else the last one it showed, else the
    /// first listed.
    pub(super) fn notebook_to_show(&self, cx: &gpui::App) -> Option<PathBuf> {
        self.context_notebook(cx)
            .or_else(|| self.drawer.chosen.clone())
            .or_else(|| listed(cx).first().cloned())
    }

    /// After a move: the drawer shows the notebook of what the window shows, with its note selected. One the pointer
    /// opened stays while the pointer is on it; another floating one closes, its work done.
    pub(super) fn sync_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.drawer.peeking {
            self.drawer.open = false;
        }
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
        let tree =
            gpui::AppContext::new(cx, |cx| NotebookTree::side(root.to_path_buf(), window, cx));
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
    pub(super) fn choose(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.tree_of(root, window, cx);
        let before = self.drawer.root();
        if before.as_deref() != Some(root) {
            let roots = listed(cx);
            let at = |r: Option<&Path>| r.and_then(|r| roots.iter().position(|x| x == r));
            let below = at(Some(root)) >= at(before.as_deref());
            self.drawer.rise = if below { RISE } else { -RISE };
        }
        self.drawer.chosen = Some(root.to_path_buf());
    }

    /// A note chosen in the drawer opens in place of what the window shows; one gone from its folder since the
    /// drawer read it is not opened, and the drawer reads the folder again.
    fn on_drawer(
        &mut self,
        tree: &Entity<NotebookTree>,
        event: &NotebookEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = match event {
            NotebookEvent::Open(path) => path,
            NotebookEvent::MenuClosed => return self.look_again(window, cx),
        };
        let (path, tree) = (path.clone(), tree.downgrade());
        let there = runtime::spawn_io(cx, {
            let path = path.clone();
            move || path.is_file()
        });
        cx.spawn_in(window, async move |this, cx| {
            let there = there.await;
            let _ = this.update_in(cx, |f, window, cx| match (there, f.shell().cloned()) {
                (false, _) => _ = tree.update(cx, |t, cx| t.gone(&path, cx)),
                (true, Some(shell)) => shell.update(cx, |s, cx| s.open(path, window, cx)),
                (true, None) => f.open_note(path, window, cx),
            });
        })
        .detach();
    }

    /// The keys left a floating drawer for the page: it closes, unless the pointer opened it, or its menu or a name
    /// typed in it has them.
    fn drawer_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.drawer_busy(cx) && !self.drawer.peeking && !self.docks(window) {
            self.drawer.open = false;
            cx.notify();
        }
    }

    /// Whether a row's menu or a name typed in place is open in the drawer, a tab's menu is open, or the drawer's
    /// edge is being dragged.
    pub(super) fn drawer_busy(&self, cx: &gpui::App) -> bool {
        self.drawer.drag.is_some()
            || self.tab_menu.is_some()
            || self.drawer.tree().is_some_and(|t| {
                let t = t.read(cx);
                t.menu.is_some() || t.list.read(cx).editing().is_some()
            })
    }

    /// Whether a note shows in a window wide enough for the drawer to dock beside it.
    fn room_to_dock(&self, window: &Window) -> bool {
        matches!(self.shown, Shown::Note(_)) && window.viewport_size().width >= px(MIN_WINDOW)
    }

    /// Whether the drawer is docked beside the page: pinned, beside a note, in a window wide enough.
    pub(super) fn docks(&self, window: &Window) -> bool {
        self.drawer.pinned && self.room_to_dock(window) && self.drawer.tree().is_some()
    }

    /// Whether the drawer is shown now, docked or floating.
    pub(super) fn drawer_shown(&self, window: &Window) -> bool {
        self.drawer.tree().is_some() && (self.drawer.open || self.docks(window))
    }

    /// Whether pinning shows something now: the drawer docked, or a notebook's page, which is the drawer at full
    /// width. Then the pointer opens no drawer over it.
    pub(super) fn pinned_view(&self, window: &Window) -> bool {
        self.drawer.pinned && (self.docks(window) || matches!(self.shown, Shown::Notebook(_)))
    }

    /// A click on the tab of `root`. Pinned, it opens that notebook's page. Unpinned, the drawer shows that notebook,
    /// opening if it is not shown; if it shows that notebook already, its page opens.
    pub(super) fn toggle_tab(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let showing = self.drawer_shown(window) && self.drawer.root().as_deref() == Some(root);
        if self.drawer.pinned || showing {
            return self.show_notebook_page(root.to_path_buf(), window, cx);
        }
        self.choose(root, window, cx);
        (self.drawer.open, self.drawer.peeking) = (true, true);
        cx.notify();
    }

    /// The sidebar button and Ctrl+\\: pin the drawer, or unpin it if pinning shows something now. Pinned, a note
    /// gets the drawer docked beside it, or floating with the keys in a narrow window; with no note, the notebook's
    /// page shows.
    pub(super) fn toggle_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pinned_view(window) {
            return self.set_pinned(false, window, cx);
        }
        let Some(root) = self.notebook_to_show(cx) else {
            return;
        };
        self.choose(&root, window, cx);
        if !matches!(self.shown, Shown::Note(_)) {
            return self.show_notebook_page(root, window, cx);
        }
        self.set_pinned(true, window, cx);
    }

    /// Escape in the drawer: a floating one closes; a docked one gives the keys back to the page.
    pub(super) fn close_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_keys = self.drawer.focus.contains_focused(window, cx);
        (self.drawer.open, self.drawer.peeking) = (false, false);
        if had_keys {
            self.focus_page(window, cx);
        }
        cx.notify();
    }

    /// Pin the drawer or unpin it, and keep that for the next launch.
    pub(super) fn set_pinned(&mut self, pinned: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.drawer.pinned = pinned;
        ui_state::update(|s| s.pinned = pinned, cx);
        self.drawer.peeking = false;
        // Pinned where it cannot dock, beside a note in a narrow window, it opens floating with the keys.
        let floats = pinned && matches!(self.shown, Shown::Note(_)) && !self.docks(window);
        self.drawer.open = floats && self.drawer.tree().is_some();
        if let Some(tree) = self.drawer.tree().filter(|_| self.drawer.open) {
            NotebookTree::focus(&tree, window, cx);
        }
        cx.notify();
    }

    /// The pointer came onto the tab of `root`, or left it: the tab stands out.
    pub(super) fn hover_tab(&mut self, root: PathBuf, over: bool, cx: &mut Context<Self>) {
        match over {
            true => self.drawer.hovered = Some(root),
            false if self.drawer.hovered.as_ref() == Some(&root) => self.drawer.hovered = None,
            // One move leaves a tab and comes onto the next in either order: leaving this one must not undo that.
            false => return,
        }
        cx.notify();
    }

    /// The page of the notebook at `root`, as a tree, in place of what the window shows. The page is the drawer at
    /// full width, so the drawer is pinned, and a floating one closes.
    pub(super) fn show_notebook_page(
        &mut self,
        root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        (self.drawer.open, self.drawer.peeking) = (false, false);
        if !self.drawer.pinned {
            self.drawer.pinned = true;
            ui_state::update(|s| s.pinned = true, cx);
        }
        let here = matches!(&self.shown, Shown::Notebook(p) if p.read(cx).root == root);
        if here {
            self.focus_page(window, cx);
            return cx.notify();
        }
        let listing = Listing {
            root,
            tree: true,
            ..Listing::default()
        };
        self.go(Screen::Notebook(listing), Move::New, window, cx);
    }
}
