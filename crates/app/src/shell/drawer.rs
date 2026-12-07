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
use super::dashboard::{Dashboard, DashboardEvent};
use super::drawer_drag::Drag;
use super::frame::{Frame, Move, Shown};
use super::history::{Listing, Screen};
use super::notebook_tree::{NotebookEvent, NotebookTree};
use super::registry::{listed, recent};
use super::ui_state;
use gpui::{
    AppContext, Bounds, Context, Entity, FocusHandle, Pixels, Subscription, Task, Window, px,
};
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

/// What a tab stands for: Home, the notebook of no folder, whose drawer lists the recent notes and whose page is the
/// dashboard; or a listed notebook, whose drawer and page show its notes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Book {
    Home,
    Folder(PathBuf),
}

impl Book {
    pub(super) fn folder(&self) -> Option<&Path> {
        match self {
            Book::Home => None,
            Book::Folder(root) => Some(root),
        }
    }
}

/// The drawer of a window.
pub(super) struct Drawer {
    trees: HashMap<PathBuf, Entity<NotebookTree>>,
    /// Home's drawer: the recent notes.
    home: Option<Entity<Dashboard>>,
    /// What it shows: the book of what the window shows, or the one whose tab was clicked.
    pub chosen: Book,
    /// Shown floating over the page.
    pub open: bool,
    /// Opened by the pointer or a tab: it goes once the pointer is away from the spine and the drawer.
    pub peeking: bool,
    /// Just unpinned by a drag: it stays, wherever the pointer was let go, until the pointer has been on it.
    pub stay: bool,
    /// The book's view always shows: docked beside a note, or as the book's page.
    pub pinned: bool,
    /// Its width floating and docked.
    pub float_width: f32,
    pub width: f32,
    /// Its edge is being dragged.
    pub drag: Option<Drag>,
    /// The tab under the pointer, which stands out; and whether it is the last tab, which adds a notebook.
    pub hovered: Option<Book>,
    pub over_add: bool,
    /// Where the drawer, the spine, and the sidebar button were last drawn, to tell whether the pointer is on them:
    /// the drawer moves between floating and docked under a still pointer, so their own enter and leave cannot be
    /// trusted to pair up.
    pub area: Area,
    pub spine: Area,
    pub button: Area,
    pub(super) hover: Option<Task<()>>,
    /// Which way the tree comes in when the book shown changes: from below, or from above if negative.
    pub rise: f32,
    pub focus: FocusHandle,
    _events: Vec<Subscription>,
}

impl Drawer {
    pub(super) fn new(cx: &mut Context<Frame>) -> Self {
        let kept = ui_state::get(cx);
        Drawer {
            trees: HashMap::new(),
            home: None,
            chosen: Book::Home,
            open: false,
            peeking: false,
            stay: false,
            pinned: kept.pinned,
            float_width: kept.float_width,
            width: kept.width,
            drag: None,
            hovered: None,
            over_add: false,
            area: Rc::default(),
            spine: Rc::default(),
            button: Rc::default(),
            hover: None,
            rise: RISE,
            focus: cx.focus_handle(),
            _events: Vec::new(),
        }
    }

    /// The tree the drawer shows, if it shows a notebook's.
    pub(super) fn tree(&self) -> Option<Entity<NotebookTree>> {
        self.trees.get(self.chosen.folder()?).cloned()
    }

    /// Home's drawer, if the drawer shows Home.
    pub(super) fn home(&self) -> Option<Entity<Dashboard>> {
        (self.chosen == Book::Home)
            .then(|| self.home.clone())
            .flatten()
    }

    /// Home's drawer entity if created, regardless of which book is currently chosen.
    pub(super) fn home_entity(&self) -> Option<Entity<Dashboard>> {
        self.home.clone()
    }

    /// Every created notebook tree in this drawer.
    pub(super) fn all_trees(&self) -> Vec<Entity<NotebookTree>> {
        self.trees.values().cloned().collect()
    }

    /// Whether the drawer has something made to show.
    fn has_view(&self) -> bool {
        self.tree().is_some() || self.home().is_some()
    }
}

impl Frame {
    /// The book of what the window shows: the note's notebook, or Home for a note in none; the page's book.
    pub(super) fn context_book(&self, cx: &gpui::App) -> Book {
        match &self.shown {
            Shown::Note(shell) => match shell.read(cx).notebook.read(cx).scope() {
                Scope::Folder(root) => Book::Folder(root.clone()),
                Scope::Loose(_) => Book::Home,
            },
            Shown::Notebook(page) => Book::Folder(page.read(cx).root.clone()),
            Shown::Dashboard(_) => Book::Home,
        }
    }

    /// Whether the window shows a book's page: the dashboard, or a notebook's page. A page is the drawer pinned,
    /// with no note beside it, so no drawer opens over it.
    pub(super) fn on_page(&self) -> bool {
        !matches!(self.shown, Shown::Note(_))
    }

    /// After a move: the drawer shows the book of what the window shows, with its note selected. One the pointer
    /// opened stays while the pointer is on it; another floating one closes, its work done. A page pins.
    pub(super) fn sync_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.drawer.peeking || self.on_page() {
            (self.drawer.open, self.drawer.peeking) = (false, false);
        }
        if self.on_page() && !self.drawer.pinned {
            self.drawer.pinned = true;
            ui_state::update(|s| s.pinned = true, cx);
        }
        let book = self.context_book(cx);
        self.choose(&book, window, cx);
        if let (Some(tree), Shown::Note(shell)) = (self.drawer.tree(), &self.shown) {
            let path = shell.read(cx).path.as_path().to_path_buf();
            tree.update(cx, |t, cx| t.reveal_note(&path, cx));
        }
    }

    /// The view of `book`, made the first time the drawer shows it.
    fn view_of(&mut self, book: &Book, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer._events.is_empty() {
            let focus = self.drawer.focus.clone();
            let left =
                cx.on_focus_out(&focus, window, |f, _, window, cx| f.drawer_left(window, cx));
            self.drawer._events.push(left);
        }
        match book {
            Book::Home if self.drawer.home.is_none() => {
                let home = cx.new(|cx| Dashboard::side(window, cx));
                let events = cx.subscribe_in(&home, window, Self::on_home);
                self.drawer._events.push(events);
                self.drawer.home = Some(home);
            }
            Book::Folder(root) if !self.drawer.trees.contains_key(root) => {
                let tree = cx.new(|cx| NotebookTree::side(root.clone(), window, cx));
                let events = cx.subscribe_in(&tree, window, Self::on_drawer);
                self.drawer._events.push(events);
                self.drawer.trees.insert(root.clone(), tree);
            }
            _ => {}
        }
    }

    /// Show `book` in the drawer from now on.
    pub(super) fn choose(&mut self, book: &Book, window: &mut Window, cx: &mut Context<Self>) {
        self.view_of(book, window, cx);
        if self.drawer.chosen != *book {
            // Home is above every notebook.
            let roots = listed(cx);
            let at = |b: &Book| match b {
                Book::Home => None,
                Book::Folder(r) => roots.iter().position(|x| x == r),
            };
            let below = at(book) >= at(&self.drawer.chosen);
            self.drawer.rise = if below { RISE } else { -RISE };
        }
        self.drawer.chosen = book.clone();
    }

    /// A note chosen in Home's drawer opens in place of what the window shows.
    fn on_home(
        &mut self,
        _: &Entity<Dashboard>,
        event: &DashboardEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            DashboardEvent::Open(paths) => {
                if let Some(path) = paths.first() {
                    self.open_here_from_drawer(path.clone(), window, cx);
                }
            }
            DashboardEvent::Lock(true) => self.lock_drawer(),
            DashboardEvent::Lock(false) => self.unlock_drawer(window, cx),
        }
    }

    /// Open the note at `path` in place of what the window shows, as a link does.
    fn open_here_from_drawer(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.shell().cloned() {
            Some(shell) => shell.update(cx, |s, cx| s.open(path, window, cx)),
            None => self.open_note(path, window, cx),
        }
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
            NotebookEvent::Lock(true) => return self.lock_drawer(),
            NotebookEvent::Lock(false) => return self.unlock_drawer(window, cx),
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
                (true, _) => f.open_here_from_drawer(path, window, cx),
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
            || self
                .drawer
                .home()
                .is_some_and(|h| h.read(cx).menu.is_some())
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
    /// Home's drawer never docks: Home has no notes of its own to sit beside.
    pub(super) fn docks(&self, window: &Window) -> bool {
        self.drawer.pinned
            && self.room_to_dock(window)
            && self.drawer.chosen != Book::Home
            && self.drawer.has_view()
    }

    /// The book the sidebar button would pin: the one the floating drawer shows, else the note's.
    fn book_to_pin(&self, window: &Window, cx: &gpui::App) -> Book {
        match self.drawer_shown(window) && !self.docks(window) {
            true => self.drawer.chosen.clone(),
            false => self.context_book(cx),
        }
    }

    /// Whether the sidebar button does something: beside a note, pinning a notebook's drawer or unpinning it. A page
    /// is the drawer already, and Home's drawer does not dock.
    pub(super) fn sidebar_works(&self, window: &Window, cx: &gpui::App) -> bool {
        !self.on_page() && (self.docks(window) || self.book_to_pin(window, cx) != Book::Home)
    }

    /// Whether the drawer is shown now, docked or floating.
    pub(super) fn drawer_shown(&self, window: &Window) -> bool {
        self.drawer.has_view() && (self.drawer.open || self.docks(window))
    }

    /// Whether pinning shows something now: the drawer docked, or a book's page, which is the drawer at full
    /// width. Then the pointer opens no drawer over it.
    pub(super) fn pinned_view(&self, window: &Window) -> bool {
        self.on_page() || (self.drawer.pinned && self.docks(window))
    }

    /// A click on the tab of `book`. Pinned, it opens that book's page. Unpinned, the drawer shows that book,
    /// opening if it is not shown; if it shows that book already, its page opens.
    pub(super) fn toggle_tab(&mut self, book: &Book, window: &mut Window, cx: &mut Context<Self>) {
        let showing = self.drawer_shown(window) && self.drawer.chosen == *book;
        if self.drawer.pinned || self.on_page() || showing {
            return self.show_page(book.clone(), window, cx);
        }
        self.choose(book, window, cx);
        (self.drawer.open, self.drawer.peeking) = (true, true);
        cx.notify();
    }

    /// The sidebar button and Ctrl+\\: beside a note, dock the drawer, or let it float again. A page is the drawer at
    /// full width, with no drawer to pin, so there they do nothing.
    pub(super) fn toggle_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.sidebar_works(window, cx) {
            return;
        }
        let book = self.book_to_pin(window, cx);
        if self.pinned_view(window) {
            return self.set_pinned(false, window, cx);
        }
        self.choose(&book, window, cx);
        self.set_pinned(true, window, cx);
    }

    /// The note a notebook's page contracts to: the notebook's note opened last, which is the note the page was
    /// expanded from if it was. Home has none, as it has no notes of its own.
    pub(super) fn contract_to(&self, cx: &gpui::App) -> Option<PathBuf> {
        match (&self.shown, self.context_book(cx)) {
            (Shown::Notebook(_), book @ Book::Folder(_)) => self.latest_note(&book, cx),
            _ => None,
        }
    }

    /// Contract a notebook's page back to its note, with the drawer docked beside it, the way the page was expanded.
    pub(super) fn contract(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.contract_to(cx) {
            self.open_note(note, window, cx);
        }
    }

    /// The note of `book` opened last: any for Home.
    pub(super) fn latest_note(&self, book: &Book, cx: &gpui::App) -> Option<PathBuf> {
        let recent = recent(cx).0;
        let mut notes = recent.into_iter().map(|n| n.path);
        match book.folder() {
            None => notes.next(),
            Some(root) => notes.find(|p| p.starts_with(root)),
        }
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

    /// The pointer came onto the tab of `book`, or left it: the tab stands out.
    pub(super) fn hover_tab(&mut self, book: Book, over: bool, cx: &mut Context<Self>) {
        match over {
            true => self.drawer.hovered = Some(book),
            false if self.drawer.hovered.as_ref() == Some(&book) => self.drawer.hovered = None,
            // One move leaves a tab and comes onto the next in either order: leaving this one must not undo that.
            false => return,
        }
        cx.notify();
    }

    /// The page of `book` in place of what the window shows: the dashboard for Home, else the notebook's page, as a
    /// tree. The page is the drawer at full width, so the drawer is pinned, and a floating one closes.
    pub(super) fn show_page(&mut self, book: Book, window: &mut Window, cx: &mut Context<Self>) {
        (self.drawer.open, self.drawer.peeking) = (false, false);
        if !self.drawer.pinned {
            self.drawer.pinned = true;
            ui_state::update(|s| s.pinned = true, cx);
        }
        if self.on_page() && self.context_book(cx) == book {
            self.focus_page(window, cx);
            return cx.notify();
        }
        let to = match book {
            Book::Home => Screen::Dashboard,
            Book::Folder(root) => Screen::Notebook(Listing {
                root,
                tree: true,
                ..Listing::default()
            }),
        };
        self.go(to, Move::New, window, cx);
    }

    /// The page of the notebook at `root`.
    pub(super) fn show_notebook_page(
        &mut self,
        root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_page(Book::Folder(root), window, cx);
    }
}
