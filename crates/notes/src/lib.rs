//! Notes in a folder tree: titles, Org IDs, in-memory link resolution, and incremental index state.
use org_model::{BlockKind, Document, DrawerBody};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

/// A link destination: a whole note or a heading with an ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub path: PathBuf,
    pub title: String,
    pub id: Option<String>,
    /// Whether the destination is a heading rather than the whole note.
    pub heading: bool,
}

/// Read-only, O(1)-indexed snapshot of a notebook with zero disk I/O on lookup.
#[derive(Clone, Debug, Default)]
pub struct Index {
    root: PathBuf,
    notes: Vec<Note>,
    by_id: HashMap<String, usize>,
    ready: bool,
}

/// Parsed link target before consulting the index or disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    Id(String),
    File(PathBuf),
    External(String),
}

/// Where an ID is defined in a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The note itself, in a drawer before its first heading.
    Note,
    /// The heading at this block.
    Heading(usize),
}

/// The notes folder for `file`: the nearest ancestor holding `.git` or `.orgarium`, else the file's own folder.
pub fn root_for(file: &Path) -> PathBuf {
    let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
    dir.ancestors()
        .find(|d| d.join(".git").exists() || d.join(".orgarium").exists())
        .map(Path::to_path_buf)
        .unwrap_or(dir)
}

/// Parse `target` relative to `from` without touching the filesystem.
pub fn parse_link(target: &str, from: &Path) -> Option<LinkTarget> {
    if let Some(id) = target.strip_prefix("id:") {
        let id = id.split("::").next().unwrap_or(id);
        return Some(LinkTarget::Id(id.to_owned()));
    }
    let file = target.strip_prefix("file:").or_else(|| {
        let looks_local = target.ends_with(".org") && !target.contains("://");
        looks_local.then_some(target)
    });
    if let Some(file) = file {
        let file = file.split("::").next().unwrap_or(file);
        let base = from.parent().unwrap_or(Path::new("."));
        return Some(LinkTarget::File(normalize(&base.join(expand(file)))));
    }
    target
        .contains(':')
        .then(|| LinkTarget::External(target.to_owned()))
}

/// Walk `.org` files under `root`, skipping hidden folders and symlinked directories.
pub fn walk_org_files(root: &Path, mut cancelled: impl FnMut() -> bool) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if cancelled() {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
            {
                continue;
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() && !ft.is_symlink() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "org") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

fn id_of(drawer: &BlockKind) -> Option<String> {
    let BlockKind::Drawer(d) = drawer else {
        return None;
    };
    let DrawerBody::Properties(props) = &d.body else {
        return None;
    };
    props
        .iter()
        .find(|p| p.key.eq_ignore_ascii_case("id"))
        .map(|p| p.value.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// Note title: the values of its `#+title:` lines joined with a space, else the first heading, else the file name.
pub fn title(doc: &Document, path: &Path) -> String {
    let titles: Vec<String> = doc
        .blocks
        .iter()
        .filter_map(|b| match &b.kind {
            BlockKind::Title(t) => Some(plain(&t.text)),
            _ => None,
        })
        .filter(|t| !t.is_empty())
        .collect();
    let heading = || {
        doc.blocks.iter().find_map(|b| match &b.kind {
            BlockKind::Heading(h) => Some(plain(&h.title)),
            _ => None,
        })
    };
    Some(titles.join(" "))
        .filter(|t| !t.is_empty())
        .or_else(heading)
        .unwrap_or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
}

fn plain(r: &org_model::Rich) -> String {
    r.text.replace(org_model::ATOM, "").trim().to_owned()
}

/// Destinations defined in one document.
pub fn notes_in(doc: &Document, path: &Path) -> Vec<Note> {
    let mut out = vec![Note {
        path: path.to_path_buf(),
        title: title(doc, path),
        id: None,
        heading: false,
    }];
    for (place, id) in ids(doc) {
        match place {
            Place::Note => out[0].id = Some(id),
            Place::Heading(i) => out.push(Note {
                path: path.to_path_buf(),
                title: heading_title(doc, i),
                id: Some(id),
                heading: true,
            }),
        }
    }
    out
}

/// Where `id` is defined in `doc`, matched without ASCII case.
pub fn locate(doc: &Document, id: &str) -> Option<Place> {
    ids(doc)
        .into_iter()
        .find_map(|(place, x)| x.eq_ignore_ascii_case(id).then_some(place))
}

fn ids(doc: &Document) -> Vec<(Place, String)> {
    let mut place = Place::Note;
    let mut out = Vec::new();
    for (i, b) in doc.blocks.iter().enumerate() {
        match &b.kind {
            BlockKind::Heading(_) => place = Place::Heading(i),
            k @ BlockKind::Drawer(_) => out.extend(id_of(k).map(|id| (place, id))),
            _ => {}
        }
    }
    out
}

fn heading_title(doc: &Document, i: usize) -> String {
    match &doc.blocks[i].kind {
        BlockKind::Heading(h) => plain(&h.title),
        _ => String::new(),
    }
}

impl Index {
    /// Build an indexed snapshot from `notes`, constructing an O(1) ID lookup table.
    pub fn from_notes(root: PathBuf, mut notes: Vec<Note>, ready: bool) -> Self {
        notes.sort_by(|a, b| a.path.cmp(&b.path));
        let mut by_id = HashMap::new();
        for (i, n) in notes.iter().enumerate() {
            if let Some(id) = &n.id {
                by_id.entry(id.to_ascii_lowercase()).or_insert(i);
            }
        }
        Self {
            root,
            notes,
            by_id,
            ready,
        }
    }

    /// Synchronously read every `.org` file under `root` (used by tests and reference checks).
    pub fn scan(root: &Path) -> Self {
        let mut notes = Vec::new();
        for path in walk_org_files(root, || false) {
            if let Ok(src) = std::fs::read_to_string(&path) {
                notes.extend(notes_in(&org_syntax::parse(&src), &path));
            }
        }
        Self::from_notes(root.to_path_buf(), notes, true)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    /// Look up the note path holding `id` (case-insensitive) in O(1).
    pub fn lookup_id(&self, id: &str) -> Option<&Path> {
        let &i = self.by_id.get(&id.to_ascii_lowercase())?;
        Some(self.notes[i].path.as_path())
    }

    /// Title of the note or heading `target` leads to, strictly in memory (zero disk I/O).
    pub fn title_of(&self, target: &str, from: &Path) -> Option<String> {
        match parse_link(target, from)? {
            LinkTarget::Id(id) => {
                let &i = self.by_id.get(&id.to_ascii_lowercase())?;
                Some(self.notes[i].title.clone())
            }
            LinkTarget::File(path) => {
                let start = self
                    .notes
                    .partition_point(|n| n.path.as_path() < path.as_path());
                self.notes[start..]
                    .iter()
                    .take_while(|n| n.path == path)
                    .find(|n| !n.heading)
                    .map(|n| n.title.clone())
            }
            LinkTarget::External(_) => None,
        }
    }

    /// The link target to write for `note` from the note at `from`.
    pub fn target(note: &Note, from: &Path) -> String {
        match &note.id {
            Some(id) => format!("id:{id}"),
            None => {
                let base = from.parent().unwrap_or(Path::new("."));
                format!("file:{}", relative(&note.path, base).display())
            }
        }
    }
}

fn expand(file: &str) -> PathBuf {
    match (file.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => Path::new(&home).join(rest),
        _ => PathBuf::from(file),
    }
}

fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => _ = out.pop(),
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

fn relative(path: &Path, base: &Path) -> PathBuf {
    let (p, b): (Vec<_>, Vec<_>) = (path.components().collect(), base.components().collect());
    let common = p.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    out.extend(std::iter::repeat_n("..", b.len() - common));
    out.extend(&p[common..]);
    out
}
