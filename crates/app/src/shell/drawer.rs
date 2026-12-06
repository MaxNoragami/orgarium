//! The drawer: a notebook's tree at the window's left, beside the spine. It floats over the page, opened from the
//! notebook's tab or by its key, and closes once used; pinned, it stays docked beside a note.
use super::frame::{Frame, Move, Shown};
use super::history::{Listing, Screen};
use super::notebook_tree::{NotebookEvent, NotebookTree};
use super::registry::names;
use super::shown;
use super::ui_state;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Styled, Subscription, Window, div, px,
};
use note_page::style;
use notebook::Scope;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ui_kit::{Button, Icon};

/// Narrower than this, a window docks no drawer: a pinned one waits to be called, and floats.
const MIN_WINDOW: f32 = 640.;
/// The floating drawer's width.
pub(super) const WIDTH: f32 = 280.;
/// How long the pointer rests on a tab before its drawer opens, and is away before a drawer it opened closes.
const HOVER: Duration = Duration::from_millis(300);
/// Key context of the drawer.
pub const DRAWER: &str = "Drawer";

/// The drawer of a window.
pub(super) struct Drawer {
    pub tree: Option<Entity<NotebookTree>>,
    pub open: bool,
    pub pinned: bool,
    /// Opened by the pointer resting on a tab: it closes as the pointer leaves, and the keys stay where they were.
    pub peeking: bool,
    pub focus: FocusHandle,
    pub split: Entity<ui_kit::SplitState>,
    hover: Option<gpui::Task<()>>,
    _events: Vec<Subscription>,
}

impl Drawer {
    pub(super) fn new(cx: &mut Context<Frame>) -> Self {
        Drawer {
            tree: None,
            open: false,
            pinned: ui_state::get(cx).pinned,
            peeking: false,
            focus: cx.focus_handle(),
            split: cx.new(|_| ui_kit::SplitState::default()),
            hover: None,
            _events: Vec::new(),
        }
    }

    pub(super) fn root(&self, cx: &App) -> Option<PathBuf> {
        self.tree.as_ref().map(|t| t.read(cx).root.clone())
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
            self.drawer.open = false;
        }
        if let Some(root) = self.context_notebook(cx) {
            self.set_drawer_notebook(&root, window, cx);
        }
        if let (Some(tree), Shown::Note(shell)) = (&self.drawer.tree, &self.shown) {
            let path = shell.read(cx).path.as_path().to_path_buf();
            tree.update(cx, |t, cx| t.reveal_note(&path, cx));
        }
    }

    fn set_drawer_notebook(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer.root(cx).as_deref() == Some(root) {
            return;
        }
        let tree = cx.new(|cx| NotebookTree::side(root.to_path_buf(), window, cx));
        let focus = self.drawer.focus.clone();
        self.drawer._events = vec![
            cx.subscribe_in(&tree, window, Self::on_drawer),
            cx.on_focus_out(&focus, window, |f, _, window, cx| f.drawer_left(window, cx)),
        ];
        self.drawer.tree = Some(tree);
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
        let busy = self.drawer.tree.as_ref().is_some_and(|t| {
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
            && self.drawer.tree.is_some()
            && window.viewport_size().width >= px(MIN_WINDOW)
    }

    /// Whether the drawer is drawn now, docked or floating.
    pub(super) fn drawer_shown(&self, window: &Window) -> bool {
        self.drawer.tree.is_some() && (self.drawer.open || self.docks(window))
    }

    /// Open the drawer on the notebook at `root`, or close it if it shows that one; the tree takes the keys.
    pub(super) fn toggle_tab(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let same = self.drawer.root(cx).as_deref() == Some(root);
        if same && self.drawer_shown(window) && !self.drawer.peeking {
            return self.close_drawer(window, cx);
        }
        self.set_drawer_notebook(root, window, cx);
        self.open_drawer(window, cx);
    }

    /// The drawer's key: open it on the notebook of what the window shows, or close it.
    pub(super) fn toggle_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer_shown(window) && !self.drawer.peeking {
            return self.close_drawer(window, cx);
        }
        if let Some(root) = self.context_notebook(cx) {
            self.set_drawer_notebook(&root, window, cx);
        }
        self.open_drawer(window, cx);
    }

    fn open_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tree) = self.drawer.tree.clone() else {
            return;
        };
        (self.drawer.open, self.drawer.peeking, self.drawer.hover) = (true, false, None);
        NotebookTree::focus(&tree, window, cx);
        cx.notify();
    }

    pub(super) fn close_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let had_keys = self.drawer.focus.contains_focused(window, cx);
        if self.docks(window) {
            self.drawer.pinned = false;
            ui_state::update(|s| s.pinned = false, cx);
        }
        (self.drawer.open, self.drawer.peeking, self.drawer.hover) = (false, false, None);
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

    /// The pointer came onto the tab of `root`, or left it: a floating drawer opens on it after a rest, without the
    /// keys, and one it opened that way closes once the pointer is away from it.
    pub(super) fn hover_tab(
        &mut self,
        root: PathBuf,
        over: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.docks(window) || (self.drawer.open && !self.drawer.peeking) {
            return;
        }
        self.drawer.hover = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(HOVER).await;
            let _ = this.update_in(cx, |f, window, cx| match over {
                true => {
                    f.set_drawer_notebook(&root, window, cx);
                    (f.drawer.open, f.drawer.peeking) = (true, true);
                    cx.notify();
                }
                false if f.drawer.peeking => f.close_drawer(window, cx),
                false => {}
            });
        }));
    }

    /// The pointer came onto a drawer it opened, which then stays, or left it, which then closes after a rest.
    fn hover_drawer(&mut self, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.drawer.peeking {
            return;
        }
        match over {
            true => self.drawer.hover = None,
            false => self.hover_tab(PathBuf::new(), false, window, cx),
        }
    }

    /// The notebook's page, as a tree, in place of what the window shows.
    fn show_notebook_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.drawer.root(cx) else {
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

    /// The drawer: the notebook's name, which opens its page, New note, New folder, and the pin, over its tree.
    pub(super) fn drawer_panel(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tree = self.drawer.tree.clone()?;
        let p = style::palette();
        let quiet = ui_kit::Palette {
            ink: style::muted(),
            ..p
        };
        let t = tree.read(cx);
        let (root, error) = (t.root.clone(), t.error.clone());
        let name = shown::notebook(&root, &names(cx), shown::home().as_deref());
        let folder = shown::folder(&root, shown::home().as_deref());
        let name = Button::new("drawer-notebook", name, p)
            .about(format!("{folder}: open the notebook's page"))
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
        let bar = div()
            .flex_none()
            .h(px(36.))
            .flex()
            .items_center()
            .gap(px(2.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .child(name),
            )
            .child(new("drawer-new-note", Icon::Plus, "New note", false))
            .child(new(
                "drawer-new-folder",
                Icon::FolderPlus,
                "New folder",
                true,
            ))
            .child(pin);
        let error = error.map(|e| {
            div()
                .flex_none()
                .px(px(8.))
                .pb(px(4.))
                .text_size(px(12.))
                .text_color(style::warn())
                .child(e)
        });
        let panel = div()
            .key_context(DRAWER)
            .track_focus(&self.drawer.focus)
            .on_action(cx.listener(|f, _: &super::CloseDrawer, w, cx| f.close_drawer(w, cx)))
            .size_full()
            .flex()
            .flex_col()
            .px(px(4.))
            .pb(px(8.))
            .bg(style::paper())
            .font_family(style::SANS)
            .text_size(px(13.))
            .child(bar)
            .children(error)
            .child(div().flex_1().min_h_0().child(tree));
        let weak = cx.weak_entity();
        Some(
            ui_kit::hover_zone("drawer", move |over, window, cx| {
                _ = weak.update(cx, |f, cx| f.hover_drawer(over, window, cx));
            })
            .size_full()
            .child(panel)
            .into_any_element(),
        )
    }
}

/// A drawer over the page, sliding out from under the spine, with room beside it for its shadow.
pub(super) fn floating(panel: AnyElement, cx: &App) -> AnyElement {
    let (w, shade) = (WIDTH, 24.);
    let sheet = div()
        .size_full()
        .bg(style::paper())
        .border_r_1()
        .border_color(style::edge())
        .shadow_lg()
        .child(panel);
    let sheet = div().size_full().occlude().child(sheet);
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(super::spine::WIDTH))
        .w(px(w + shade))
        .pr(px(shade))
        .overflow_hidden()
        .child(ui_kit::slide_in("drawer-slide", w, sheet, cx))
        .into_any_element()
}
