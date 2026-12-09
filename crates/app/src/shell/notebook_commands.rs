//! Row commands on the notebook page and drawer, delegating all disk/state mutations to `files`.
use super::files;
use super::notebook_tree::{NotebookEvent, NotebookTree};
use super::tabs;
use gpui::{
    App, AppContext, ClipboardItem, Context, Entity, IntoElement, ParentElement, Pixels, Point,
    SharedString, Styled, Subscription, Task, Window, div,
};
use note_page::style;
use std::path::{Path, PathBuf};
use ui_kit::menu::{Commands, MenuEvent};

pub(super) struct Open {
    pub menu: Entity<Commands>,
    row: Row,
    actions: Vec<Action>,
    _events: Subscription,
}

#[derive(Clone, Debug)]
enum Row {
    Note(PathBuf),
    Folder(PathBuf),
}

impl Row {
    fn path(&self) -> &PathBuf {
        match self {
            Row::Note(p) | Row::Folder(p) => p,
        }
    }

    /// The same kind of row at `path`.
    fn at(&self, path: PathBuf) -> Row {
        match self {
            Row::Note(_) => Row::Note(path),
            Row::Folder(_) => Row::Folder(path),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Action {
    Open,
    OpenNewWindow,
    NewNoteHere,
    NewFolderHere,
    RenameTitle,
    RenameFile,
    RenameFolder,
    Trash,
    Reveal,
    CopyLink,
}

/// Folder row ids are this prefix plus the folder's path in the notebook.
pub(super) const FOLDER_ID: &str = "folder:";
/// Sentinel row id for an in-place new note currently being named.
pub(super) const NEW_NOTE_ID: &str = "new-note:";

impl NotebookTree {
    fn row(&self, id: &str) -> Option<Row> {
        match id.strip_prefix(FOLDER_ID) {
            Some(rel) => Some(Row::Folder(
                rel.split('/')
                    .filter(|s| !s.is_empty())
                    .fold(self.folder.clone(), |p, part| p.join(part)),
            )),
            None => runtime::decode_path(id).map(Row::Note),
        }
    }

    pub(super) fn show_menu(
        &mut self,
        id: &str,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.row(id) else {
            return;
        };
        let entries: Vec<(&'static str, Action)> = match &row {
            Row::Note(_) => vec![
                ("Open", Action::Open),
                ("Open in new window", Action::OpenNewWindow),
                ("Rename title", Action::RenameTitle),
                ("Rename file", Action::RenameFile),
                ("Move to trash", Action::Trash),
                ("Show in file manager", Action::Reveal),
                ("Copy link", Action::CopyLink),
            ],
            Row::Folder(_) => vec![
                ("New note here", Action::NewNoteHere),
                ("New folder here", Action::NewFolderHere),
                ("Rename", Action::RenameFolder),
                ("Move to trash", Action::Trash),
                ("Show in file manager", Action::Reveal),
            ],
        };
        let items = entries
            .iter()
            .map(|(l, _)| (SharedString::from(*l), true))
            .collect();
        let actions = entries.into_iter().map(|(_, a)| a).collect();
        let menu = cx.new(|cx| Commands::new("Commands", items, at, style::palette(), window, cx));
        let _events = cx.subscribe_in(&menu, window, |p, _, e: &MenuEvent, w, cx| {
            p.on_menu(e, w, cx)
        });
        self.menu = Some(Open {
            menu,
            row,
            actions,
            _events,
        });
        self.list.update(cx, |l, cx| l.hold(true, cx));
        cx.emit(NotebookEvent::Lock(true));
        cx.notify();
    }

    fn on_menu(&mut self, event: &MenuEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.menu.take() else {
            return;
        };
        self.list.clone().update(cx, |l, cx| {
            l.hold(false, cx);
            l.focus(window, cx);
        });
        if let MenuEvent::Picked(n) = event
            && let Some(&action) = open.actions.get(*n)
        {
            self.run(open.row, action, window, cx);
        }
        if self.menu.is_none() && self.list.read(cx).editing().is_none() {
            cx.emit(NotebookEvent::Lock(false));
        }
        cx.notify();
    }

    fn run(&mut self, row: Row, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.id(&row);
        match (row, action) {
            (Row::Note(p), Action::Open) => cx.emit(NotebookEvent::Open(p)),
            (Row::Note(p), Action::OpenNewWindow) => {
                super::dashboard_commands::open_new_window(p, cx)
            }
            (Row::Folder(p), Action::NewNoteHere) => self.new_note(p, window, cx),
            (Row::Folder(p), Action::NewFolderHere) => self.new_folder(p, cx),
            (_, Action::RenameTitle) => self.start_rename_title(&id, window, cx),
            (_, Action::RenameFile) => self.start_rename_file(&id, window, cx),
            (_, Action::RenameFolder) => self.start_rename(&id, window, cx),
            (_, Action::Trash) => self.trash(&id, cx),
            (Row::Note(p) | Row::Folder(p), Action::Reveal) => cx.reveal_path(&p),
            (Row::Note(p), Action::CopyLink) => self.copy_link(&p, cx),
            _ => {}
        }
    }

    fn id(&self, row: &Row) -> SharedString {
        match row {
            Row::Note(p) => runtime::encode_path(p).into(),
            Row::Folder(p) => {
                let rel = p.strip_prefix(&self.folder).unwrap_or(p);
                let rel: Vec<_> = rel.iter().map(|n| n.to_string_lossy()).collect();
                format!("{FOLDER_ID}{}", rel.join("/")).into()
            }
        }
    }

    /// F2: edits what the active view shows — filename in tree view, title in list view, or folder name.
    pub(super) fn start_rename(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.row(id) {
            Some(Row::Note(_)) if self.tree() => self.start_rename_file(id, window, cx),
            Some(Row::Note(_)) => self.start_rename_title(id, window, cx),
            Some(Row::Folder(p)) => {
                self.rename_file_only = true;
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.list
                    .update(cx, |l, cx| l.edit(id.to_owned().into(), &name, window, cx));
                cx.emit(NotebookEvent::Lock(true));
            }
            None => {}
        }
    }

    /// Rename title: edit `#+title:` in place without renaming the file on disk.
    pub(super) fn start_rename_title(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Row::Note(p)) = self.row(id) else {
            return;
        };
        self.rename_file_only = false;
        let name = self
            .notes
            .iter()
            .find(|n| n.path == p)
            .map(|n| n.title.clone())
            .unwrap_or_else(|| notebook::stem(&p));
        self.list
            .update(cx, |l, cx| l.edit(id.to_owned().into(), &name, window, cx));
        cx.emit(NotebookEvent::Lock(true));
    }

    /// Rename file: edit the file's stem on disk without modifying `#+title:`.
    pub(super) fn start_rename_file(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Row::Note(p)) = self.row(id) else {
            return;
        };
        self.rename_file_only = true;
        let name = notebook::stem(&p);
        self.list
            .update(cx, |l, cx| l.edit(id.to_owned().into(), &name, window, cx));
        cx.emit(NotebookEvent::Lock(true));
    }

    pub(super) fn rename(&mut self, id: &str, to: &str, cx: &mut Context<Self>) {
        if id == NEW_NOTE_ID {
            return self.commit_new_note(to, cx);
        }
        let file_only = std::mem::take(&mut self.rename_file_only);
        let Some(row) = self.row(id) else {
            return;
        };
        let from = row.path().clone();
        let root = self.root.clone();
        let task = match &row {
            Row::Note(_) if !file_only => files::rename_title(root, from, to.to_owned(), cx),
            Row::Note(_) => files::rename_file(root, from, to.to_owned(), true, cx),
            Row::Folder(_) => files::rename_file(root, from, to.to_owned(), false, cx),
        };
        self.after_path(
            task,
            move |p, new_path, cx| {
                p.reveal = Some(p.id(&row.at(new_path)));
                p.show(cx);
            },
            cx,
        );
    }

    /// Moves the row's file or folder into the folder row `into`, or to the top of the tree's folder.
    pub(super) fn move_row(&mut self, id: &str, into: Option<&str>, cx: &mut Context<Self>) {
        let (Some(row), dir) = (self.row(id), into.map(|i| self.row(i))) else {
            return;
        };
        let dir = match dir {
            None => self.folder.clone(),
            Some(Some(Row::Folder(dir))) => dir,
            Some(_) => return,
        };
        let from = row.path().clone();
        let Some(name) = from.file_name() else {
            return;
        };
        let to = dir.join(name);
        if dir.starts_with(&from) || to == from {
            return;
        }
        let task = files::move_path(self.root.clone(), from, to.clone(), cx);
        let new = self.id(&row.at(to));
        self.after(
            task,
            move |p, cx| {
                p.reveal = Some(new);
                p.show(cx);
            },
            cx,
        );
    }

    pub(super) fn trash(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(row) = self.row(id) else {
            return;
        };
        let task = files::trash_path(self.root.clone(), row.path().clone(), cx);
        self.after(task, |_, _| {}, cx);
    }

    /// Directory where `New note` / `New folder` creates items: selected folder, selected note's
    /// folder in tree view, else the tab's inbox.
    pub(super) fn target_dir(&self, cx: &App) -> PathBuf {
        let Some(selected) = self.list.read(cx).selected(cx) else {
            return self.inbox.clone();
        };
        if let Some(rel) = selected.strip_prefix(FOLDER_ID) {
            return self.folder.join(rel);
        }
        if self.view.tree
            && let Some(path) = runtime::decode_path(&selected)
            && let Some(parent) = path.parent()
            && parent.starts_with(&self.folder)
        {
            return parent.to_path_buf();
        }
        self.inbox.clone()
    }

    pub(super) fn lists(&self, dir: &Path) -> bool {
        dir.starts_with(&self.folder)
    }

    pub(super) fn current(&self, cx: &App) -> bool {
        let spine = tabs::spine(cx);
        let reach = tabs::find(&self.tab, &spine).reach(&spine);
        reach.is_some_and(|r| {
            r.root == self.root && r.folder == self.folder && r.inbox == self.inbox
        })
    }

    /// Starts naming a new note in place inside `dir`. Creating and opening happen on Enter; Escape cancels cleanly.
    pub(super) fn new_note(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        if !self.filter.read(cx).value().is_empty() {
            self.filter
                .update(cx, |f, cx| f.set_value(String::new(), window, cx));
        }
        self.pending_new_note = Some(dir);
        self.show(cx);
        let id: SharedString = NEW_NOTE_ID.into();
        self.list.update(cx, |l, cx| {
            l.select(&id, cx);
            l.edit(id, "", window, cx);
        });
        cx.emit(NotebookEvent::Lock(true));
    }

    pub(super) fn cancel_pending_new_note(&mut self, cx: &mut Context<Self>) {
        if self.pending_new_note.take().is_some() {
            self.show(cx);
        }
    }

    pub(super) fn draft_row(
        &self,
        view: super::notebook_rows::View,
    ) -> Option<(String, ui_kit::Row)> {
        let dir = self.pending_new_note.as_ref()?;
        let folder = super::notebook_rows::relative(&self.folder, dir);
        let row = ui_kit::Row {
            id: NEW_NOTE_ID.into(),
            cells: vec!["".into()],
            icon: view.tree.then_some(ui_kit::Icon::FileText),
            ..ui_kit::Row::default()
        };
        Some((folder, row))
    }

    fn commit_new_note(&mut self, raw: &str, cx: &mut Context<Self>) {
        let Some(dir) = self.pending_new_note.take() else {
            return;
        };
        let Some(task) = files::name_new_note(self.root.clone(), dir, raw, cx) else {
            return self.show(cx);
        };
        self.show(cx);
        self.after_path(
            task,
            |p, path, cx| {
                p.reveal = Some(p.id(&Row::Note(path.clone())));
                p.show(cx);
                cx.emit(NotebookEvent::Open(path));
            },
            cx,
        );
    }

    /// Creates a folder in `dir`, shows it in the tree, and edits its name.
    pub(super) fn new_folder(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let task = files::create_folder(self.root.clone(), dir, cx);
        self.after_path(
            task,
            |p, path, cx| {
                p.reveal = Some(p.id(&Row::Folder(path)));
                p.edit_revealed = true;
                p.clear_filter(cx);
                p.set_tree(true, cx);
            },
            cx,
        );
    }

    #[cfg(test)]
    pub(super) fn copy_link_for_test(&mut self, path: &PathBuf, cx: &mut Context<Self>) {
        self.copy_link(path, cx);
    }

    /// Copies an `id:` link if the note has an ID, else a `file:` link.
    fn copy_link(&mut self, path: &PathBuf, cx: &mut Context<Self>) {
        let Some(note) = self.notes.iter().find(|n| &n.path == path) else {
            return;
        };
        let target = match &note.id {
            Some(id) => format!("id:{id}"),
            None => notebook::file_target(&note.path, super::shown::home().as_deref()),
        };
        let link = format!("[[{target}][{}]]", note.title);
        cx.write_to_clipboard(ClipboardItem::new_string(link));
    }

    fn after(
        &mut self,
        task: Task<Result<(), String>>,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self._work = Some(cx.spawn(async move |this, cx| {
            let done = task.await;
            let _ = this.update(cx, |p, cx| match done {
                Ok(()) => {
                    then(p, cx);
                    cx.notify();
                }
                Err(e) => p.fail(e, cx),
            });
        }));
    }

    fn after_path(
        &mut self,
        task: Task<Result<PathBuf, String>>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self._work = Some(cx.spawn(async move |this, cx| {
            let done = task.await;
            let _ = this.update(cx, |p, cx| match done {
                Ok(path) => {
                    then(p, path, cx);
                    cx.notify();
                }
                Err(e) => p.fail(e, cx),
            });
        }));
    }

    fn fail(&mut self, why: String, cx: &mut Context<Self>) {
        self.error = Some(why);
        cx.notify();
    }

    pub(super) fn failure(&self) -> impl IntoElement + use<> {
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .whitespace_nowrap()
            .text_color(style::warn())
            .children(self.error.clone())
    }
}
