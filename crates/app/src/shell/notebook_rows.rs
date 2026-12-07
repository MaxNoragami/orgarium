//! The rows of a notebook's page: its notes as a list, or under their folders, filtered and sorted.
use super::notebook_commands::FOLDER_ID;
use super::notebook_tree::{Key, Note};
use super::shown;
use gpui::SharedString;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use ui_kit::{Cell, Column, Icon, Row};

/// How wide a drawer is before it shows each column beyond the title.
const MODIFIED_FROM: f32 = 380.;
const TAGS_FROM: f32 = 540.;
const FOLDER_FROM: f32 = 700.;

/// How the notes are shown: as one list or as a tree of folders; and in a drawer, how wide it is, which decides the
/// columns beyond the title.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct View {
    pub tree: bool,
    /// In a drawer: a note opens on one click, and the columns follow its width.
    pub side: bool,
    pub width: f32,
}

impl View {
    pub(super) fn page(tree: bool) -> Self {
        View {
            tree,
            side: false,
            width: f32::INFINITY,
        }
    }

    /// The columns shown, and what each shows: in a drawer, more as it widens; the folder only in the list, as the
    /// tree's rows say it.
    pub(super) fn keys(self) -> Vec<Key> {
        let at = |from: f32| self.width >= from;
        let mut keys = vec![Key::Title];
        if !self.tree && at(FOLDER_FROM) {
            keys.push(Key::Folder);
        }
        if at(TAGS_FROM) {
            keys.push(Key::Tags);
        }
        if at(MODIFIED_FROM) {
            keys.push(Key::Modified);
        }
        keys
    }
}

pub(super) fn columns(view: View) -> Vec<Column> {
    let column = |k: &Key| match k {
        Key::Title => Column::fill(if view.tree { "Name" } else { "Title" }),
        Key::Folder => Column::fixed("Folder", 160.),
        Key::Tags => Column::fixed("Tags", 200.),
        Key::Modified => Column::fixed("Modified", 100.).end(),
    };
    view.keys().iter().map(column).collect()
}

pub(super) fn note_row(
    n: &Note,
    view: View,
    modified: Option<&SystemTime>,
    now: chrono::DateTime<chrono::Local>,
) -> Row {
    let when = modified
        .map(|t| shown::modified(*t, now))
        .unwrap_or_default();
    let label = if view.tree {
        n.file_name()
    } else {
        n.title.clone()
    };
    let cell = |k: Key| match k {
        Key::Title => label.clone().into(),
        Key::Folder => n.folder.clone().into(),
        Key::Tags => Cell::Tags(n.tags.iter().map(|t| t.clone().into()).collect()),
        Key::Modified => when.clone().into(),
    };
    Row {
        id: runtime::encode_path(&n.path).into(),
        cells: view.keys().into_iter().map(cell).collect(),
        icon: view.tree.then_some(Icon::FileText),
        ..Row::default()
    }
}

/// The notes under their folders, and the folders in `dirs` even with no notes: the folders first, by name, then
/// the notes in their order. An optional `draft` row (folder relative path + row) is placed inside its folder.
pub(super) fn folders(
    notes: &[&Note],
    dirs: &[String],
    draft: Option<(&str, Row)>,
    row: &dyn Fn(&Note) -> Row,
) -> Vec<Row> {
    #[derive(Default)]
    struct Dir<'a> {
        dirs: BTreeMap<String, Dir<'a>>,
        notes: Vec<&'a Note>,
        draft: Option<Row>,
    }
    fn rows(dir: &mut Dir, at: &str, row: &dyn Fn(&Note) -> Row) -> Vec<Row> {
        let mut names: Vec<String> = dir.dirs.keys().cloned().collect();
        names.sort_by_key(|n| n.to_lowercase());
        let mut out: Vec<Row> = names
            .iter()
            .map(|name| {
                let path = if at.is_empty() {
                    name.clone()
                } else {
                    format!("{at}/{name}")
                };
                let children = rows(dir.dirs.get_mut(name).unwrap(), &path, row);
                Row {
                    id: SharedString::from(format!("{FOLDER_ID}{path}")),
                    cells: vec![name.clone().into()],
                    children,
                    icon: Some(Icon::Folder),
                    folder: true,
                }
            })
            .collect();
        if let Some(d) = dir.draft.take() {
            out.push(d);
        }
        out.extend(dir.notes.iter().map(|n| row(n)));
        out
    }
    fn at<'a, 'b>(top: &'b mut Dir<'a>, folder: &str) -> &'b mut Dir<'a> {
        let mut dir = top;
        for name in folder.split('/').filter(|s| !s.is_empty()) {
            dir = dir.dirs.entry(name.to_owned()).or_default();
        }
        dir
    }
    let mut top = Dir::default();
    for folder in dirs {
        at(&mut top, folder);
    }
    for note in notes {
        at(&mut top, &note.folder).notes.push(note);
    }
    if let Some((folder, row)) = draft {
        at(&mut top, folder).draft = Some(row);
    }
    rows(&mut top, "", row)
}

/// Whether `note` is one the filter keeps: every word in its title or filename, and every `#tag` among its tags.
pub(super) fn matches(note: &Note, filter: &str) -> bool {
    let title = note.title.to_lowercase();
    let file = note.file_name().to_lowercase();
    filter.split_whitespace().all(|word| {
        let word = word.to_lowercase();
        match word.strip_prefix('#') {
            Some(tag) => note.tags.iter().any(|t| t.to_lowercase().starts_with(tag)),
            None => title.contains(&word) || file.contains(&word),
        }
    })
}

pub(super) fn compare(
    key: Key,
    tree: bool,
    a: &Note,
    b: &Note,
    modified: &HashMap<PathBuf, SystemTime>,
) -> std::cmp::Ordering {
    let text = |s: &str| s.to_lowercase();
    match key {
        Key::Title if tree => text(&a.file_name()).cmp(&text(&b.file_name())),
        Key::Title => text(&a.title).cmp(&text(&b.title)),
        Key::Folder => text(&a.folder).cmp(&text(&b.folder)),
        Key::Tags => a.tags.cmp(&b.tags),
        Key::Modified => modified.get(&a.path).cmp(&modified.get(&b.path)),
    }
}

/// `note`'s folder inside `root`, with `/` between names, and empty at the top.
pub(super) fn inside(root: &Path, note: &Path) -> String {
    note.parent().map(|d| relative(root, d)).unwrap_or_default()
}

/// `path` inside `root`, with `/` between names.
pub(super) fn relative(root: &Path, path: &Path) -> String {
    let names = path
        .strip_prefix(root)
        .into_iter()
        .flat_map(|d| d.iter())
        .map(|n| n.to_string_lossy());
    names.collect::<Vec<_>>().join("/")
}

/// When each file at `paths` changed, for those that can be read.
pub(super) fn modified(paths: &[PathBuf]) -> HashMap<PathBuf, SystemTime> {
    let changed = |p: &PathBuf| Some((p.clone(), std::fs::metadata(p).ok()?.modified().ok()?));
    paths.iter().filter_map(changed).collect()
}

/// Whether `id` is among the rows built from `kept` and `dirs`.
pub(super) fn row_shown(tree: bool, id: &str, kept: &[&Note], dirs: &[String]) -> bool {
    match id.strip_prefix(FOLDER_ID) {
        Some(rel) => {
            let under = |f: &str| f == rel || f.starts_with(&format!("{rel}/"));
            tree && (dirs.iter().any(|d| d == rel) || kept.iter().any(|n| under(&n.folder)))
        }
        None => kept.iter().any(|n| runtime::encode_path(&n.path) == id),
    }
}

impl Note {
    pub(super) fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}
