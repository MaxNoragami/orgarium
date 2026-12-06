//! The drawer: a notebook's tree beside the spine, full height, with a header of its own. The pointer on the spine
//! opens it over the page, as an outlined card, on the notebook of what the window shows; a click on another tab
//! moves it to that notebook, and a click on the tab of the one it shows opens that notebook's page. It stays while
//! the pointer is on the spine or on it, notes opened from it and all, and goes once the pointer is away. The sidebar
//! button and Ctrl+\\ pin it: docked beside a note, flat, until they unpin it. Widened far, either way, it gives way
//! to the notebook's page; docked and dragged narrow, it unpins.
use super::frame::{Frame, Move, Shown};
use super::history::{Listing, Screen};
use super::notebook_tree::{NotebookEvent, NotebookTree};
use super::registry::listed;
use super::ui_state;
use gpui::{
    AppContext, Bounds, Context, Entity, FocusHandle, Pixels, Subscription, Task, Window, px,
};
use notebook::Scope;
use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// Narrower than this, a window docks no drawer: a pinned one waits to be called, and floats.
const MIN_WINDOW: f32 = 640.;
/// The floating drawer's width at first, and its inset from the window's edges.
pub(super) const WIDTH: f32 = 280.;
pub(super) const INSET: f32 = 4.;
/// How long the pointer rests on the spine before the drawer opens, and how long it may be away from the spine and
/// the drawer, crossing between them, before the drawer goes.
const REST: Duration = Duration::from_millis(150);
const GRACE: Duration = Duration::from_millis(300);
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
    /// Opened by the pointer: it goes once the pointer is away from the spine and the drawer.
    pub peeking: bool,
    /// Docked beside notes, by the sidebar button.
    pub pinned: bool,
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
    /// Where the drawer and the spine were last drawn, to tell whether the pointer is on them: the drawer moves
    /// between floating and docked under a still pointer, so their own enter and leave cannot be trusted to pair up.
    pub area: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub spine: Rc<Cell<Option<Bounds<Pixels>>>>,
    hover: Option<Task<()>>,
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
            peeking: false,
            pinned: ui_state::get(cx).pinned,
            float_width: ui_state::get(cx).float_width,
            drag_from: None,
            beyond: false,
            hovered: None,
            over_cover: false,
            area: Rc::default(),
            spine: Rc::default(),
            hover: None,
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
        let path = match event {
            NotebookEvent::Open(path) => path,
            NotebookEvent::MenuClosed => {
                return self.hover_drawer_or_spine(false, false, window, cx);
            }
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

    /// The keys left a floating drawer for the page: it closes, unless its menu or a name typed in it has them.
    fn drawer_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.drawer_busy(cx) && !self.drawer.peeking && !self.docks(window) {
            self.drawer.open = false;
            cx.notify();
        }
    }

    /// Whether a row's menu or a name typed in place is open in the drawer.
    fn drawer_busy(&self, cx: &gpui::App) -> bool {
        self.drawer.tree().is_some_and(|t| {
            let t = t.read(cx);
            t.menu.is_some() || t.list.read(cx).editing().is_some()
        })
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

    /// A click on the tab of `root`: the drawer shows that notebook, opening if it is not shown; if it shows that
    /// notebook already, the notebook's page takes the window.
    pub(super) fn toggle_tab(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let showing = self.drawer_shown(window) && self.drawer.root().as_deref() == Some(root);
        if showing {
            return self.show_notebook_page(root.to_path_buf(), window, cx);
        }
        self.choose(root, window, cx);
        if !self.drawer_shown(window) {
            (self.drawer.open, self.drawer.peeking) = (true, true);
        }
        cx.notify();
    }

    /// The sidebar button and Ctrl+\\: pin the drawer, docked beside notes, or unpin it. Where it cannot dock, pinned,
    /// it opens floating with the keys, until they go elsewhere.
    pub(super) fn toggle_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(root) = self
            .context_notebook(cx)
            .or_else(|| self.drawer.chosen.clone())
        {
            self.choose(&root, window, cx);
        }
        self.set_pinned(!self.drawer.pinned, window, cx);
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

    pub(super) fn set_pinned(&mut self, pinned: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.drawer.pinned = pinned;
        ui_state::update(|s| s.pinned = pinned, cx);
        // A fresh divider, at the width kept.
        self.drawer.split = cx.new(|_| ui_kit::SplitState::default());
        self.drawer.peeking = false;
        self.drawer.open = pinned && !self.docks(window) && self.drawer.tree().is_some();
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

    /// The pointer came onto the spine or the drawer, or left one. Resting on the spine, it opens the drawer on the
    /// notebook of what the window shows; away from both a little while, a drawer it opened goes, and the drawer
    /// goes back to that notebook.
    pub(super) fn hover_drawer_or_spine(
        &mut self,
        spine: bool,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (shown, wait) = (self.drawer_shown(window), if over { REST } else { GRACE });
        if over && (shown || !spine) {
            self.drawer.hover = None;
            return;
        }
        self.drawer.hover = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |f, window, cx| f.hover_settled(over, window, cx));
        }));
    }

    fn hover_settled(&mut self, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        let at = window.mouse_position();
        let on = |c: &Rc<Cell<Option<Bounds<Pixels>>>>| c.get().is_some_and(|b| b.contains(&at));
        let on_drawer = self.drawer_shown(window) && on(&self.drawer.area);
        if over && on(&self.drawer.spine) && !self.drawer_shown(window) {
            if let Some(root) = self
                .context_notebook(cx)
                .or_else(|| self.drawer.chosen.clone())
            {
                self.choose(&root, window, cx);
            }
            (self.drawer.open, self.drawer.peeking) = (self.drawer.tree().is_some(), true);
        } else if !over && !on(&self.drawer.spine) && !on_drawer {
            // A row's menu or a name typed in place keeps the drawer, and it looks again once they are done.
            if self.drawer_busy(cx) {
                return self.hover_drawer_or_spine(false, false, window, cx);
            }
            if self.drawer.peeking {
                (self.drawer.open, self.drawer.peeking) = (false, false);
            }
            if let Some(root) = self.context_notebook(cx) {
                self.choose(&root, window, cx);
            }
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
        (self.drawer.open, self.drawer.peeking) = (false, false);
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
