//! Notes in a folder tree: titles, Org IDs, in-memory link resolution, and incremental index state.
mod rewrite;
mod scope;
mod title;
use org_model::{BlockKind, Document, DrawerBody};
pub use rewrite::{file_target, remap_path, rewrite_links_edits};
pub use scope::{Filter, Scan, Scope};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
pub use title::{
    apply_edits, check_name, explicit_title, explicit_title_in, new_note_content, renamed_path,
    sanitize_filename, set_title_edits, stem, stem_matches_title, title,
};

/// A link destination: a whole note or a heading with an ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub path: PathBuf,
    pub title: String,
    /// True when `title` comes from an explicit `#+title:` line rather than the file stem.
    pub titled: bool,
    pub id: Option<String>,
    /// Whether the destination is a heading rather than the whole note.
    pub heading: bool,
    /// The note's `#+filetags:`, each once, in order. A heading has none of its own here.
    pub tags: Vec<String>,
}

/// Read-only, O(1)-indexed snapshot of a notebook with zero disk I/O on lookup.
#[derive(Clone, Debug, Default)]
pub struct Index {
    root: PathBuf,
    notes: Vec<Note>,
    folders: Vec<PathBuf>,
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

/// Parse `target` relative to `from` without touching the filesystem.
pub fn parse_link(target: &str, from: &Path) -> Option<LinkTarget> {
    if let Some(id) = target.strip_prefix("id:") {
        let id = id.split("::").next().unwrap_or(id);
        return Some(LinkTarget::Id(id.to_owned()));
    }
    let file = target.strip_prefix("file:").or_else(|| {
        let head = target.split("::").next().unwrap_or(target);
        let looks_local = head.ends_with(".org") && !head.contains(':');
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

/// A note's title and file tags, as [`title`] and [`file_tags`] find them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub title: String,
    pub titled: bool,
    pub tags: Vec<String>,
}

/// The title and file tags of the note in the file at `path`, read from disk.
pub fn read_summary(path: &Path) -> std::io::Result<Summary> {
    let doc = org_syntax::parse(&std::fs::read_to_string(path)?);
    let explicit = explicit_title(&doc);
    Ok(Summary {
        titled: explicit.is_some(),
        title: explicit.unwrap_or_else(|| title(&doc, path)),
        tags: file_tags(&doc),
    })
}

/// The tags of every `#+filetags:` line in `doc`, each once, in order, as Org reads them all.
pub fn file_tags(doc: &Document) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for b in &doc.blocks {
        let BlockKind::Keyword(k) = &b.kind else {
            continue;
        };
        if !k.key.eq_ignore_ascii_case("filetags") {
            continue;
        }
        for tag in org_syntax::tags::file_tags(&k.value.text) {
            if !out.iter().any(|t| t == tag) {
                out.push(tag.to_owned());
            }
        }
    }
    out
}

/// Destinations defined in one document.
pub fn notes_in(doc: &Document, path: &Path) -> Vec<Note> {
    let explicit = explicit_title(doc);
    let mut out = vec![Note {
        path: path.to_path_buf(),
        titled: explicit.is_some(),
        title: explicit.unwrap_or_else(|| title(doc, path)),
        id: None,
        heading: false,
        tags: file_tags(doc),
    }];
    for (place, id) in ids(doc) {
        match place {
            Place::Note => out[0].id = Some(id),
            Place::Heading(i) => out.push(Note {
                path: path.to_path_buf(),
                title: heading_title(doc, i),
                titled: false,
                id: Some(id),
                heading: true,
                tags: Vec::new(),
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
        BlockKind::Heading(h) => title::plain(&h.title),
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
            folders: Vec::new(),
            by_id,
            ready,
        }
    }

    pub fn with_folders(mut self, folders: Vec<PathBuf>) -> Self {
        self.folders = folders;
        self
    }

    /// Synchronously read every note the folder `root` covers (used by tests and reference checks).
    pub fn scan(root: &Path) -> Self {
        let mut notes = Vec::new();
        let scan = Scope::Folder(root.to_path_buf()).scan(|| false);
        for path in scan.notes {
            if let Ok(src) = std::fs::read_to_string(&path) {
                notes.extend(notes_in(&org_syntax::parse(&src), &path));
            }
        }
        Self::from_notes(root.to_path_buf(), notes, true).with_folders(scan.folders)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// The folders under the root, sorted, including those with no notes.
    pub fn folders(&self) -> &[PathBuf] {
        &self.folders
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
                format!("file:{}", rewrite::slash_path(&relative(&note.path, base)))
            }
        }
    }
}

fn expand(file: &str) -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    match (file.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) if !home.is_empty() => Path::new(&home).join(rest),
        _ => PathBuf::from(file),
    }
}

pub(crate) fn normalize(p: &Path) -> PathBuf {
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

pub(crate) fn relative(path: &Path, base: &Path) -> PathBuf {
    let (p, b): (Vec<_>, Vec<_>) = (path.components().collect(), base.components().collect());
    let common = p.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    out.extend(std::iter::repeat_n("..", b.len() - common));
    out.extend(&p[common..]);
    out
}
