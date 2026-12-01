//! Notes in a folder tree: titles, Org IDs, in-memory link resolution, and incremental index state.
use org_model::{BlockKind, Document, DrawerBody};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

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
    paths: HashSet<PathBuf>,
    ready: bool,
    revision: u64,
}

/// Parsed link target before consulting the index or disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    Id(String),
    File(PathBuf),
    External(String),
}

/// Where a link leads: a note (with optional ID to locate) or an external URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Note { path: PathBuf, id: Option<String> },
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
    /// Build an indexed snapshot from `notes`, constructing O(1) ID and path lookup tables.
    pub fn from_notes(root: PathBuf, mut notes: Vec<Note>, ready: bool, revision: u64) -> Self {
        notes.sort_by(|a, b| a.path.cmp(&b.path));
        let mut by_id = HashMap::new();
        let mut paths = HashSet::new();
        for (i, n) in notes.iter().enumerate() {
            paths.insert(n.path.clone());
            if let Some(id) = &n.id {
                by_id.entry(id.to_ascii_lowercase()).or_insert(i);
            }
        }
        Self {
            root,
            notes,
            by_id,
            paths,
            ready,
            revision,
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
        Self::from_notes(root.to_path_buf(), notes, true, 1)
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

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Look up the note path holding `id` (case-insensitive) in O(1).
    pub fn lookup_id(&self, id: &str) -> Option<&Path> {
        let &i = self.by_id.get(&id.to_ascii_lowercase())?;
        Some(self.notes[i].path.as_path())
    }

    /// Resolve `target` strictly in memory with zero disk I/O.
    pub fn resolve(&self, target: &str, from: &Path) -> Option<Destination> {
        match parse_link(target, from)? {
            LinkTarget::Id(id) => self.lookup_id(&id).map(|p| Destination::Note {
                path: p.to_path_buf(),
                id: Some(id),
            }),
            LinkTarget::File(path) => self
                .paths
                .contains(&path)
                .then_some(Destination::Note { path, id: None }),
            LinkTarget::External(url) => Some(Destination::External(url)),
        }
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

/// Mutable builder producing immutable `Arc<Index>` snapshots only when indexed entries change.
#[derive(Clone, Debug)]
pub struct IndexState {
    root: PathBuf,
    by_file: BTreeMap<PathBuf, Vec<Note>>,
    ready: bool,
    revision: u64,
}

impl IndexState {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            by_file: BTreeMap::new(),
            ready: false,
            revision: 0,
        }
    }

    /// Update one file's entries; returns `true` only if titles or IDs actually changed.
    pub fn upsert_file(&mut self, path: PathBuf, entries: Vec<Note>) -> bool {
        if self.by_file.get(&path) == Some(&entries) {
            return false;
        }
        self.by_file.insert(path, entries);
        self.revision += 1;
        true
    }

    /// Apply a batch of parsed files; returns `true` if any file's entries changed.
    pub fn upsert_batch(&mut self, batch: Vec<(PathBuf, Vec<Note>)>) -> bool {
        let mut changed = false;
        for (path, entries) in batch {
            if self.by_file.get(&path) != Some(&entries) {
                self.by_file.insert(path, entries);
                changed = true;
            }
        }
        if changed {
            self.revision += 1;
        }
        changed
    }

    /// Remove a deleted file's entries; returns `true` if it was present.
    pub fn remove_file(&mut self, path: &Path) -> bool {
        let removed = self.by_file.remove(path).is_some();
        if removed {
            self.revision += 1;
        }
        removed
    }

    /// Drop indexed files not matching `keep`; returns `true` if any were removed.
    pub fn retain_paths(&mut self, mut keep: impl FnMut(&Path) -> bool) -> bool {
        let before = self.by_file.len();
        self.by_file.retain(|p, _| keep(p));
        let changed = self.by_file.len() != before;
        if changed {
            self.revision += 1;
        }
        changed
    }

    /// Mark whether the initial scan has completed; returns `true` if the flag changed.
    pub fn set_ready(&mut self, ready: bool) -> bool {
        if self.ready == ready {
            return false;
        }
        self.ready = ready;
        self.revision += 1;
        true
    }

    pub fn snapshot(&self) -> Arc<Index> {
        let notes = self.by_file.values().flatten().cloned().collect();
        Arc::new(Index::from_notes(
            self.root.clone(),
            notes,
            self.ready,
            self.revision,
        ))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_on_several_lines_is_their_values_joined_with_a_space() {
        let doc = org_syntax::parse("#+title: A\n#+author: x\n#+title: B\n* H\n#+title: C\n");
        assert_eq!(title(&doc, Path::new("n.org")), "A B C");
    }

    #[test]
    fn indexes_titles_ids_and_resolves_links() {
        let dir = std::env::temp_dir().join(format!("notes-{}", std::process::id()));
        let sub = dir.join("zettel");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        let a = sub.join("a.org");
        let b = dir.join("b.org");
        std::fs::write(&a, ":PROPERTIES:\n:ID: AAA\n:END:\n#+title: Alpha\n* Part\n:PROPERTIES:\n:ID: PPP\n:END:\n").unwrap();
        std::fs::write(&b, "* Beta heading\n").unwrap();
        let index = Index::scan(&root_for(&a));
        let titles: Vec<_> = index
            .notes()
            .iter()
            .map(|n| (n.title.as_str(), n.id.as_deref()))
            .collect();
        assert_eq!(
            titles,
            [
                ("Beta heading", None),
                ("Alpha", Some("AAA")),
                ("Part", Some("PPP"))
            ]
        );
        assert_eq!(
            index.resolve("id:PPP", &b),
            Some(Destination::Note {
                path: a.clone(),
                id: Some("PPP".into())
            })
        );
        let doc = org_syntax::parse(&std::fs::read_to_string(&a).unwrap());
        assert_eq!(locate(&doc, "ppp"), Some(Place::Heading(2)));
        assert_eq!(locate(&doc, "AAA"), Some(Place::Note));
        assert_eq!(locate(&doc, "BBB"), None);
        assert_eq!(
            index.resolve("file:../b.org", &a),
            Some(Destination::Note {
                path: b.clone(),
                id: None
            })
        );
        assert_eq!(Index::target(&index.notes()[0], &a), "file:../b.org");
        assert!(matches!(
            index.resolve("https://x.org", &a),
            Some(Destination::External(_))
        ));
        for (target, from, title) in [
            ("id:aaa", &a, Some("Alpha")),
            ("id:AAA", &a, Some("Alpha")),
            ("id:ppp", &b, Some("Part")),
            ("file:a.org", &a, Some("Alpha")),
            ("file:../b.org", &a, Some("Beta heading")),
            ("id:none", &a, None),
            ("https://x.org", &a, None),
        ] {
            assert_eq!(index.title_of(target, from).as_deref(), title, "{target}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
