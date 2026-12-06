//! What a notebook's rows offer: a note can be opened, renamed, sent to the trash, shown, or linked to, and a folder
//! can take a new note, be renamed, sent to the trash, or shown.
use super::files;
use super::notebook_page::{NotebookEvent, NotebookPage};
use super::registry::{bin, forget_under, moved, open_under};
use gpui::{
    AppContext, ClipboardItem, Context, Entity, IntoElement, ParentElement, Pixels, Point,
    SharedString, Styled, Subscription, Task, Window, div,
};
use note_page::style;
use std::path::PathBuf;
use ui_kit::menu::{Commands, MenuEvent};
use ui_kit::{Button, Icon};

/// The commands shown for a row, and the row they are for.
pub(super) struct Open {
    pub menu: Entity<Commands>,
    row: Row,
    _events: Subscription,
}

/// A row of the page, by what it stands for.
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
}

const NOTE: [&str; 6] = [
    "Open",
    "Open in new window",
    "Rename",
    "Move to trash",
    "Show in file manager",
    "Copy link",
];
const FOLDER: [&str; 4] = [
    "New note here",
    "Rename",
    "Move to trash",
    "Show in file manager",
];

/// The prefix of a folder's row id, before its path inside the notebook.
pub(super) const FOLDER_ID: &str = "folder:";

impl NotebookPage {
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
        let labels: &[&str] = match row {
            Row::Note(_) => &NOTE,
            Row::Folder(_) => &FOLDER,
        };
        let items = labels
            .iter()
            .map(|l| (SharedString::from(*l), true))
            .collect();
        let menu = cx.new(|cx| Commands::new("Commands", items, at, style::palette(), window, cx));
        let _events = cx.subscribe_in(&menu, window, |p, _, e: &MenuEvent, w, cx| {
            p.on_menu(e, w, cx)
        });
        self.menu = Some(Open { menu, row, _events });
        self.list.update(cx, |l, cx| l.hold(true, cx));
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
        if let MenuEvent::Picked(n) = event {
            self.run(open.row, *n, window, cx);
        }
        cx.notify();
    }

    /// Do the `n`th command of `row`'s menu.
    fn run(&mut self, row: Row, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.id(&row);
        match (row, n) {
            (Row::Note(p), 0) => cx.emit(NotebookEvent::Open(p)),
            (Row::Note(p), 1) => super::commands::open_new_window(p, cx),
            (Row::Note(_), 2) | (Row::Folder(_), 1) => self.start_rename(&id, window, cx),
            (Row::Note(_), 3) | (Row::Folder(_), 2) => self.trash(&id, cx),
            (Row::Note(p), 4) | (Row::Folder(p), 3) => cx.reveal_path(&p),
            (Row::Note(p), _) => self.copy_link(&p, cx),
            (Row::Folder(p), _) => self.new_note(p, cx),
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

    /// F2: type the row's new name in its place, from its file's name without `.org`, or its folder's.
    pub(super) fn start_rename(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.row(id) else {
            return;
        };
        let name = match &row {
            Row::Note(p) => p.file_stem(),
            Row::Folder(p) => p.file_name(),
        };
        let name = name
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let id = SharedString::from(id.to_owned());
        self.list.update(cx, |l, cx| l.edit(id, &name, window, cx));
    }

    /// Give the row `id` the file name `to`, unless it is the same, a window has the note open, or the name will
    /// not do.
    pub(super) fn rename(&mut self, id: &str, to: &str, cx: &mut Context<Self>) {
        let Some(row) = self.row(id) else {
            return;
        };
        let from = row.path().clone();
        let to = match files::renamed(&from, to, matches!(row, Row::Note(_))) {
            Ok(to) if to == from => return,
            Ok(to) => to,
            Err(e) => return self.fail(e, cx),
        };
        if open_under(&from, cx) {
            return self.fail("Close the note's window to rename it.".into(), cx);
        }
        let (f, t) = (from.clone(), to.clone());
        let renamed = runtime::spawn_io(cx, move || files::rename(&f, &t));
        let new = self.id(&match row {
            Row::Note(_) => Row::Note(to.clone()),
            Row::Folder(_) => Row::Folder(to.clone()),
        });
        self.after(
            renamed,
            move |p, cx| {
                moved(&from, &to, cx);
                p.reveal = Some(new);
            },
            cx,
        );
    }

    /// Delete: send the row's note or folder to the OS's trash, unless a window has a note there open.
    pub(super) fn trash(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(row) = self.row(id) else {
            return;
        };
        let path = row.path().clone();
        if open_under(&path, cx) {
            return self.fail(
                "Close the note's window to move it to the trash.".into(),
                cx,
            );
        }
        let (p, bin) = (path.clone(), bin(cx));
        let trashed = runtime::spawn_io(cx, move || files::to_trash(&p, bin.as_deref()));
        self.after(trashed, move |_, cx| forget_under(&path, cx), cx);
    }

    /// Start a note in `dir`, and open it.
    pub(super) fn new_note(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let made = runtime::spawn_io(cx, move || files::new_note(&dir));
        self._work = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |p, cx| match made {
                Ok(path) => cx.emit(NotebookEvent::Open(path)),
                Err(e) => p.fail(e.to_string(), cx),
            });
        }));
    }

    #[cfg(test)]
    pub(super) fn copy_link_for_test(&mut self, path: &PathBuf, cx: &mut Context<Self>) {
        self.copy_link(path, cx);
    }

    /// Copy a link to the note: by its ID if it has one, else by its file, as Org stores a link.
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

    /// Once `task` is done, `then`, or say why it was not.
    fn after<E: ToString + 'static>(
        &mut self,
        task: Task<Result<(), E>>,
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
                Err(e) => p.fail(e.to_string(), cx),
            });
        }));
    }

    fn fail(&mut self, why: String, cx: &mut Context<Self>) {
        self.error = Some(why);
        cx.notify();
    }

    /// The last command's failure, if any, beside the notebook's name.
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

    /// New note, at the top of the notebook.
    pub(super) fn new_note_button(&self, cx: &mut Context<Self>) -> Button {
        let root = self.root.clone();
        Button::new("new-note", "New note", style::palette())
            .icon(Icon::Plus)
            .on_click(cx.listener(move |p, _, _, cx| p.new_note(root.clone(), cx)))
    }
}
