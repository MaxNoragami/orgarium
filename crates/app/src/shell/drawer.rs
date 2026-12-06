//! The drawer: a notebook's tree beside the spine, full height, with a header of its own. Only clicks and keys move
//! it. A notebook's tab opens it on that notebook, and a second click goes to the notebook's page; the sidebar button
//! and Ctrl+\\ open and close it on the notebook of what the window shows. It floats over the page as an outlined
//! card, and closes once used; pinned, it docks beside a note, flat. Widened far, either way, it gives way to the
//! notebook's page; docked and dragged narrow, it floats again.
use super::frame::{Frame, Move, Shown};
use super::history::{Listing, Screen};
use super::notebook_tree::{NotebookEvent, NotebookTree};
use super::registry::listed;
use super::ui_state;
use gpui::{AppContext, Bounds, Context, Entity, FocusHandle, Pixels, Subscription, Window, px};
use notebook::Scope;
use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Narrower than this, a window docks no drawer: a pinned one waits to be called, and floats.
const MIN_WINDOW: f32 = 640.;
/// The floating drawer's width at first, and its inset from the window's edges.
pub(super) const WIDTH: f32 = 280.;
pub(super) const INSET: f32 = 4.;
/// How far the tree rises or falls as the drawer moves to another notebook.
const RISE: f32 = 14.;
/// Key context of the drawer.
pub const DRAWER: &str = "Drawer";

/// The drawer of a window.
pub(super) struct Drawer {
    trees: HashMap<PathBuf, Entity<NotebookTree>>,
    /// The notebook it shows: the one of what the window shows, or the one whose tab was clicked.
    pub chosen: Option<PathBuf>,
    /// Shown floating over the page.
    pub open: bool,
    /// Docked beside notes, rather than floating.
    pub pinned: bool,
    /// Pinned, but put away for now by its button or its key.
    pub hidden: bool,
    /// Its width floating, as its edge was last dragged.
    pub float_width: f32,
    /// Its width floating when the drag of its edge began.
    pub drag_from: Option<f32>,
    /// Its edge is dragged so far that letting go gives way to the notebook's page.
    pub beyond: bool,
    /// The tab under the pointer, which stands out.
    pub hovered: Option<PathBuf>,
    /// The pointer is on the binder's cover, which then stands out.
    pub over_cover: bool,
    /// Where the drawer was last drawn, so a drag of its edge knows where it starts.
    pub area: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Which way the tree comes in when the notebook shown changes: from below, or from above if negative.
    pub rise: f32,
    pub focus: FocusHandle,
    pub split: Entity<ui_kit::SplitState>,
    _events: Vec<Subscription>,
}

impl Drawer {
    pub(super) fn new(cx: &mut Context<Frame>) -> Self {
        Drawer {
            trees: HashMap::new(),
            chosen: None,
            open: false,
            pinned: ui_state::get(cx).pinned,
            hidden: false,
            float_width: ui_state::get(cx).float_width,
            drag_from: None,
            beyond: false,
            hovered: None,
            over_cover: false,
            area: Rc::default(),
            rise: RISE,
            focus: cx.focus_handle(),
            split: cx.new(|_| ui_kit::SplitState::default()),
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

    /// After a move: the drawer shows the notebook of what the window shows, with its note selected, and a floating
    /// drawer closes, its work done.
    pub(super) fn sync_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drawer.open = false;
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
        let NotebookEvent::Open(path) = event;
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

    /// The keys left a floating drawer for the page: it closes, unless its menu or a name typed in it has them.
    fn drawer_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let busy = self.drawer.tree().is_some_and(|t| {
            let t = t.read(cx);
            t.menu.is_some() || t.list.read(cx).editing().is_some()
        });
        if !busy && !self.docks(window) {
            self.drawer.open = false;
            cx.notify();
        }
    }

    /// Whether the drawer is docked beside the page: pinned and not put away, beside a note, in a window wide enough.
    pub(super) fn docks(&self, window: &Window) -> bool {
        self.drawer.pinned
            && !self.drawer.hidden
            && matches!(self.shown, Shown::Note(_))
            && self.drawer.tree().is_some()
            && window.viewport_size().width >= px(MIN_WINDOW)
    }

    /// Whether the drawer is shown now, docked or floating.
    pub(super) fn drawer_shown(&self, window: &Window) -> bool {
        self.drawer.tree().is_some() && (self.drawer.open || self.docks(window))
    }

    /// A click on the tab of `root`: the drawer opens on that notebook, with the keys; if it shows that notebook
    /// already, the notebook's page takes the window.
    pub(super) fn toggle_tab(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let showing = self.drawer_shown(window) && self.drawer.root().as_deref() == Some(root);
        if showing {
            return self.show_notebook_page(root.to_path_buf(), window, cx);
        }
        self.choose(root, window, cx);
        self.open_drawer(window, cx);
    }

    /// The sidebar button and the drawer's key: open the drawer on the notebook of what the window shows, or put it
    /// away.
    pub(super) fn toggle_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer_shown(window) {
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
        self.drawer.hidden = false;
        self.drawer.open = !self.docks(window);
        NotebookTree::focus(&tree, window, cx);
        cx.notify();
    }

    /// Put the drawer away: a floating one closes, a docked one hides, pinned still, until it is called again.
    pub(super) fn close_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_keys = self.drawer.focus.contains_focused(window, cx);
        if self.docks(window) {
            self.drawer.hidden = true;
        }
        self.drawer.open = false;
        if had_keys {
            self.focus_page(window, cx);
        }
        cx.notify();
    }

    /// Dock the drawer beside notes from now on; or let it float, open over the page.
    pub(super) fn toggle_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_pinned(!self.drawer.pinned, window, cx);
    }

    pub(super) fn set_pinned(&mut self, pinned: bool, window: &mut Window, cx: &mut Context<Self>) {
        (self.drawer.pinned, self.drawer.hidden) = (pinned, false);
        ui_state::update(|s| s.pinned = pinned, cx);
        // A fresh divider, at the width kept.
        self.drawer.split = cx.new(|_| ui_kit::SplitState::default());
        self.drawer.open = !self.docks(window) && self.drawer.tree().is_some();
        if let Some(tree) = self.drawer.tree().filter(|_| self.drawer.open) {
            NotebookTree::focus(&tree, window, cx);
        }
        cx.notify();
    }

    /// The pointer came onto the tab of `root`, or left it: the tab stands out, and nothing else moves.
    pub(super) fn hover_tab(&mut self, root: PathBuf, over: bool, cx: &mut Context<Self>) {
        match over {
            true => self.drawer.hovered = Some(root),
            false if self.drawer.hovered.as_ref() == Some(&root) => self.drawer.hovered = None,
            // One move leaves a tab and comes onto the next in either order: leaving this one must not undo that.
            false => return,
        }
        cx.notify();
    }

    /// The page of the notebook at `root`, as a tree, in place of what the window shows; a floating drawer closes.
    pub(super) fn show_notebook_page(
        &mut self,
        root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drawer.open = false;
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
