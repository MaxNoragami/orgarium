//! Row commands on the notebook page and drawer, delegating all disk/state mutations to `files`.
use super::files;
use super::notebook_tree::{NotebookEvent, NotebookTree};
use gpui::{
    AppContext, ClipboardItem, Context, Entity, IntoElement, ParentElement, Pixels, Point,
    SharedString, Styled, Subscription, Task, Window, div,
};
use note_page::style;
use std::path::PathBuf;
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
    Rename,
    RenameFile,
    Trash,
    Reveal,
    CopyLink,
}

/// Folder row ids are this prefix plus the folder's path in the notebook.
pub(super) const FOLDER_ID: &str = "folder:";

impl NotebookTree {
    fn row(&self, id: &str) -> Option<Row> {
        match id.strip_prefix(FOLDER_ID) {
            Some(rel) => Some(Row::Folder(self.root.join(rel))),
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
            Row::Note(p) => {
                let titled = self
                    .notes
                    .iter()
                    .find(|n| &n.path == p)
                    .is_some_and(|n| n.titled);
                let mut v = vec![
                    ("Open", Action::Open),
                    ("Open in new window", Action::OpenNewWindow),
                    ("Rename", Action::Rename),
                ];
                if titled {
                    v.push(("Rename file", Action::RenameFile));
                }
                v.extend([
                    ("Move to trash", Action::Trash),
                    ("Show in file manager", Action::Reveal),
                    ("Copy link", Action::CopyLink),
                ]);
                v
            }
            Row::Folder(_) => vec![
                ("New note here", Action::NewNoteHere),
                ("New folder here", Action::NewFolderHere),
                ("Rename", Action::Rename),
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
        cx.notify();
    }

    fn on_menu(&mut self, event: &MenuEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.menu.take() else {
            return;
        };
        cx.emit(NotebookEvent::MenuClosed);
        self.list.clone().update(cx, |l, cx| {
            l.hold(false, cx);
            l.focus(window, cx);
        });
        if let MenuEvent::Picked(n) = event
            && let Some(&action) = open.actions.get(*n)
        {
            self.run(open.row, action, window, cx);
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
            (Row::Folder(p), Action::NewNoteHere) => self.new_note(p, cx),
            (Row::Folder(p), Action::NewFolderHere) => self.new_folder(p, cx),
            (_, Action::Rename) => self.start_rename(&id, window, cx),
            (_, Action::RenameFile) => self.start_rename_file(&id, window, cx),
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
                let rel = p.strip_prefix(&self.root).unwrap_or(p);
                let rel: Vec<_> = rel.iter().map(|n| n.to_string_lossy()).collect();
                format!("{FOLDER_ID}{}", rel.join("/")).into()
            }
        }
    }

    /// F2 / Rename: edit what the row shows (the note's title, or the folder's name) in place.
    pub(super) fn start_rename(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.row(id) else {
            return;
        };
        self.rename_file_only = false;
        let name = match &row {
            Row::Note(p) => self
                .notes
                .iter()
                .find(|n| &n.path == p)
                .map(|n| n.title.clone())
                .unwrap_or_else(|| {
                    p.file_stem()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                }),
            Row::Folder(p) => p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        };
        let id = SharedString::from(id.to_owned());
        self.list.update(cx, |l, cx| l.edit(id, &name, window, cx));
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
        let name = p
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let id = SharedString::from(id.to_owned());
        self.list.update(cx, |l, cx| l.edit(id, &name, window, cx));
    }

    pub(super) fn rename(&mut self, id: &str, to: &str, cx: &mut Context<Self>) {
        let file_only = std::mem::take(&mut self.rename_file_only);
        let Some(row) = self.row(id) else {
            return;
        };
        let from = row.path().clone();
        let root = self.root.clone();
        let task = match &row {
            Row::Note(_) if !file_only => files::rename_note(root, from, to.to_owned(), cx),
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

    /// Moves the row's file or folder into the folder row `into`, or to the notebook's top.
    pub(super) fn move_row(&mut self, id: &str, into: Option<&str>, cx: &mut Context<Self>) {
        let (Some(row), dir) = (self.row(id), into.map(|i| self.row(i))) else {
            return;
        };
        let dir = match dir {
            None => self.root.clone(),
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

    pub(super) fn new_note(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let task = files::create_note(self.root.clone(), dir, cx);
        self.after_path(task, |_, path, cx| cx.emit(NotebookEvent::Open(path)), cx);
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
            None => format!(
                "file:{}",
                super::shown::folder(path, super::shown::home().as_deref())
            ),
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
