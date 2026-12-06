//! What the dashboard's rows offer: a recent note can be opened, shown, or taken off the list, and a notebook
//! opened, shown, renamed, or taken off `config.toml`.
use super::dashboard::{Dashboard, DashboardEvent};
use super::registry::forget;
use gpui::{AppContext, Context, Entity, Pixels, Point, SharedString, Subscription, Window};
use note_page::style;
use runtime::CanonicalPath;
use std::path::PathBuf;
use ui_kit::ListEvent;
use ui_kit::menu::{Commands, MenuEvent};

/// The commands shown for a row, and the row they are for.
pub(super) struct Open {
    pub menu: Entity<Commands>,
    row: Row,
    _events: Subscription,
}

/// A row of the dashboard, by what it stands for.
#[derive(Clone, Debug)]
enum Row {
    Recent(PathBuf),
    Notebook(PathBuf),
}

const RECENT: [&str; 4] = [
    "Open",
    "Open in new window",
    "Show in file manager",
    "Remove from recent",
];
const NOTEBOOK: [&str; 4] = ["Open", "Show in file manager", "Rename", "Remove from list"];

impl Dashboard {
    pub(super) fn on_recent(
        &mut self,
        event: &ListEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = |id: &SharedString| runtime::decode_path(id);
        match event {
            ListEvent::Open(id) => cx.emit(DashboardEvent::Open(path(id).into_iter().collect())),
            ListEvent::Sort(column) => self.sort_by(*column, cx),
            ListEvent::Menu { id, at } => {
                if let Some(p) = path(id) {
                    self.show_menu(Row::Recent(p), *at, window, cx);
                }
            }
            ListEvent::Remove(id) => {
                if let Some(p) = path(id) {
                    self.run(Row::Recent(p), 3, window, cx);
                }
            }
            ListEvent::Rename(_) | ListEvent::Renamed { .. } => {}
        }
    }

    pub(super) fn on_notebooks(
        &mut self,
        event: &ListEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = |id: &SharedString| runtime::decode_path(id);
        match event {
            ListEvent::Open(id) => {
                if let Some(r) = root(id) {
                    cx.emit(DashboardEvent::OpenNotebook(r));
                }
            }
            ListEvent::Sort(column) => self.sort_notebooks(*column, cx),
            ListEvent::Menu { id, at } => {
                if let Some(r) = root(id) {
                    self.show_menu(Row::Notebook(r), *at, window, cx);
                }
            }
            ListEvent::Remove(id) | ListEvent::Rename(id) => {
                let n = if matches!(event, ListEvent::Remove(_)) {
                    3
                } else {
                    2
                };
                if let Some(r) = root(id) {
                    self.run(Row::Notebook(r), n, window, cx);
                }
            }
            ListEvent::Renamed { id, to } => {
                if let Some(r) = root(id) {
                    let named = (!to.is_empty()).then(|| to.clone());
                    let task = super::notebooks::rename(r, named, cx);
                    self.after(task, cx);
                }
            }
        }
    }

    fn show_menu(
        &mut self,
        row: Row,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let labels = match row {
            Row::Recent(_) => RECENT,
            Row::Notebook(_) => NOTEBOOK,
        };
        let items = labels
            .iter()
            .map(|l| (SharedString::from(*l), true))
            .collect();
        let p = style::palette();
        let menu = cx.new(|cx| Commands::new("Commands", items, at, p, window, cx));
        let _events = cx.subscribe_in(&menu, window, |d, _, e: &MenuEvent, w, cx| {
            d.on_menu(e, w, cx)
        });
        let list = match row {
            Row::Recent(_) => self.recent.clone(),
            Row::Notebook(_) => self.notebooks.clone(),
        };
        list.update(cx, |l, cx| l.hold(true, cx));
        self.menu = Some(Open { menu, row, _events });
        cx.notify();
    }

    fn on_menu(&mut self, event: &MenuEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.menu.take() else {
            return;
        };
        let list = match open.row {
            Row::Recent(_) => self.recent.clone(),
            Row::Notebook(_) => self.notebooks.clone(),
        };
        list.update(cx, |l, cx| {
            l.hold(false, cx);
            l.focus(window, cx);
        });
        if let MenuEvent::Picked(n) = event {
            self.run(open.row, *n, window, cx);
        }
        cx.notify();
    }

    /// Do the `n`th command of `row`'s menu.
    fn run(&mut self, row: Row, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        match (row, n) {
            (Row::Recent(p), 0) => cx.emit(DashboardEvent::Open(vec![p])),
            (Row::Recent(p), 1) => open_new_window(p, cx),
            (Row::Recent(p), 2) | (Row::Notebook(p), 1) => cx.reveal_path(&p),
            (Row::Recent(p), _) => {
                forget(&p, cx);
                self.entries.retain(|e| e.path != p);
                self.show(cx);
            }
            (Row::Notebook(r), 0) => cx.emit(DashboardEvent::OpenNotebook(r)),
            (Row::Notebook(r), 2) => {
                let home = super::shown::home();
                let name = super::shown::notebook(&r, &super::registry::names(cx), home.as_deref());
                let id = runtime::encode_path(&r).into();
                self.notebooks
                    .update(cx, |l, cx| l.edit(id, &name, window, cx));
            }
            (Row::Notebook(r), _) => {
                let task = super::notebooks::unlist(r, cx);
                self.after(task, cx);
            }
        }
    }

    /// Once `task` has changed `config.toml`, list the notebooks again, or report why it did not.
    fn after(&mut self, task: gpui::Task<Result<(), String>>, cx: &mut Context<Self>) {
        self._work = Some(cx.spawn(async move |this, cx| {
            let done = task.await;
            let _ = this.update(cx, |d, cx| match done {
                Ok(()) => {
                    d.show_notebooks(cx);
                    d.read_entries(cx);
                }
                Err(e) => crate::report(e),
            });
        }));
    }
}

/// Open the note at `path` in a window of its own, or bring forward the one that has it.
pub(super) fn open_new_window<T: 'static>(path: PathBuf, cx: &mut Context<T>) {
    let resolve = runtime::spawn_io(cx, move || CanonicalPath::resolve(&path));
    cx.spawn(async move |_, cx| {
        if let Ok(path) = resolve.await {
            cx.update(|cx| crate::open_or_focus(path, cx));
        }
    })
    .detach();
}
