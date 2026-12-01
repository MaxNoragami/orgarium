//! Immutable, O(1)-indexed notebook snapshot shared via `Arc` with zero disk I/O on lookup.
use crate::{Destination, Note, expand, normalize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Parsed link target before consulting the notebook index or disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    Id(String),
    File(PathBuf),
    External(String),
}

/// Parse `target` relative to the note at `from` without touching the filesystem.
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
            let hidden = path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'));
            if hidden {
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

/// Read-only snapshot of indexed notes with O(1) ID and path lookups and zero disk I/O.
#[derive(Clone, Debug)]
pub struct IndexSnapshot {
    root: PathBuf,
    notes: Vec<Note>,
    by_id: HashMap<String, usize>,
    paths: HashSet<PathBuf>,
    ready: bool,
    revision: u64,
}

impl IndexSnapshot {
    pub fn empty(root: PathBuf) -> Self {
        Self {
            root,
            notes: Vec::new(),
            by_id: HashMap::new(),
            paths: HashSet::new(),
            ready: false,
            revision: 0,
        }
    }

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

    /// Resolve `target` strictly in memory with no disk calls.
    pub fn resolve_in_memory(&self, target: &str, from: &Path) -> Option<Destination> {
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
}

/// Mutable builder producing immutable [`IndexSnapshot`]s only when indexed entries change.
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
        if self.by_file.remove(path).is_some() {
            self.revision += 1;
            true
        } else {
            false
        }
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

    pub fn snapshot(&self) -> Arc<IndexSnapshot> {
        let notes = self.by_file.values().flatten().cloned().collect();
        Arc::new(IndexSnapshot::from_notes(
            self.root.clone(),
            notes,
            self.ready,
            self.revision,
        ))
    }
}
