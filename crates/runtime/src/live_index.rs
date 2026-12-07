//! Pure, generation-ordered notebook index state producing immutable `Arc<Index>` snapshots.
use notebook::{Index, Note};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Pure, generation-ordered index state producing immutable `Arc<Index>` snapshots.
#[derive(Clone, Debug)]
pub struct LiveIndex {
    root: PathBuf,
    files: BTreeMap<PathBuf, (u64, Option<Vec<Note>>)>,
    folders: BTreeMap<PathBuf, (u64, bool)>,
    gen_seq: u64,
    scan_floor: u64,
    ready: bool,
}

impl LiveIndex {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            files: BTreeMap::new(),
            folders: BTreeMap::new(),
            gen_seq: 0,
            scan_floor: 0,
            ready: false,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn next_gen(&mut self) -> u64 {
        self.gen_seq += 1;
        self.gen_seq
    }

    /// Record a live edit for `path` at a fresh generation; returns `true` only if entries changed.
    pub fn upsert(&mut self, path: PathBuf, entries: Vec<Note>) -> bool {
        let g = self.next_gen();
        self.apply_changes(g, vec![(path, entries)], Vec::new())
    }

    /// Remove `path` at a fresh generation; returns `true` if it held indexed entries.
    pub fn remove(&mut self, path: PathBuf) -> bool {
        let g = self.next_gen();
        self.apply_changes(g, Vec::new(), vec![path])
    }

    /// Apply parsed files and removals from `op_gen`, ignoring any path with a newer generation.
    pub fn apply_changes(
        &mut self,
        op_gen: u64,
        parsed: Vec<(PathBuf, Vec<Note>)>,
        removed: Vec<PathBuf>,
    ) -> bool {
        let mut changed = false;
        let updates = parsed
            .into_iter()
            .map(|(p, v)| (p, Some(v)))
            .chain(removed.into_iter().map(|p| (p, None)));
        for (path, next) in updates {
            let floor = self
                .files
                .get(&path)
                .map_or(self.scan_floor, |(g, _)| (*g).max(self.scan_floor));
            if floor > op_gen {
                continue;
            }
            changed |= self.files.get(&path).and_then(|(_, v)| v.as_ref()) != next.as_ref();
            self.files.insert(path, (op_gen, next));
        }
        changed
    }

    /// Record a new folder (and its ancestors inside root) at a fresh generation.
    pub fn add_folder(&mut self, dir: PathBuf) -> bool {
        if !dir.starts_with(&self.root) || dir == self.root {
            return false;
        }
        let g = self.next_gen();
        let mut changed = false;
        let mut cur = dir.as_path();
        while cur != self.root && cur.starts_with(&self.root) {
            let p = cur.to_path_buf();
            changed |= !self.folders.get(&p).is_some_and(|(_, on)| *on);
            self.folders.insert(p, (g, true));
            let Some(parent) = cur.parent() else { break };
            cur = parent;
        }
        changed
    }

    /// Update indexed files and folders in place when `from` moves to `to`.
    pub fn moved(&mut self, from: &Path, to: &Path) -> bool {
        let g = self.next_gen();
        let moved_files = self.remap_files(from, to, g);
        let moved_dirs = self.remap_folders(from, to, g);
        moved_files || moved_dirs
    }

    fn remap_files(&mut self, from: &Path, to: &Path, g: u64) -> bool {
        let moved: Vec<(PathBuf, PathBuf, Vec<Note>)> = self
            .files
            .iter()
            .filter_map(|(p, (_, v))| {
                let next = notebook::remap_path(p, from, to)?;
                let mut notes = v.clone()?;
                for n in &mut notes {
                    n.path = next.clone();
                    if !n.heading && !n.titled {
                        n.title = next
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                    }
                }
                Some((p.clone(), next, notes))
            })
            .collect();
        let changed = !moved.is_empty();
        for (old, next, notes) in moved {
            self.files.insert(old, (g, None));
            if next.starts_with(&self.root) {
                self.files.insert(next, (g, Some(notes)));
            }
        }
        changed
    }

    fn remap_folders(&mut self, from: &Path, to: &Path, g: u64) -> bool {
        let moved: Vec<(PathBuf, PathBuf)> = self
            .folders
            .iter()
            .filter_map(|(d, (_, on))| {
                (*on)
                    .then(|| Some((d.clone(), notebook::remap_path(d, from, to)?)))
                    .flatten()
            })
            .collect();
        let changed = !moved.is_empty();
        for (old, next) in moved {
            self.folders.insert(old, (g, false));
            if next.starts_with(&self.root) && next != self.root {
                self.folders.insert(next, (g, true));
            }
        }
        changed
    }

    /// Remove every file and folder at or under `path` at a fresh generation.
    pub fn remove_under(&mut self, path: &Path) -> bool {
        let g = self.next_gen();
        let files: Vec<PathBuf> = self
            .files
            .iter()
            .filter(|(p, (_, v))| v.is_some() && p.starts_with(path))
            .map(|(p, _)| p.clone())
            .collect();
        let dirs: Vec<PathBuf> = self
            .folders
            .iter()
            .filter(|(d, (_, on))| *on && d.starts_with(path))
            .map(|(d, _)| d.clone())
            .collect();
        let changed = !files.is_empty() || !dirs.is_empty();
        for p in files {
            self.files.insert(p, (g, None));
        }
        for d in dirs {
            self.folders.insert(d, (g, false));
        }
        changed
    }

    /// Takes the folders a scan found at `op_gen`; returns `true` if they changed.
    pub fn set_folders(&mut self, op_gen: u64, folders: Vec<PathBuf>) -> bool {
        let seen: HashSet<PathBuf> = folders.into_iter().collect();
        let mut changed = false;
        for dir in &seen {
            let floor = self
                .folders
                .get(dir)
                .map_or(self.scan_floor, |(g, _)| (*g).max(self.scan_floor));
            if floor > op_gen {
                continue;
            }
            changed |= !self.folders.get(dir).is_some_and(|(_, on)| *on);
            self.folders.insert(dir.clone(), (op_gen, true));
        }
        self.folders.retain(|d, (g, on)| {
            if *g > op_gen {
                return true;
            }
            if !seen.contains(d) {
                changed |= *on;
                return false;
            }
            *on
        });
        changed
    }

    /// Prune entries absent from `seen` at or before `scan_gen` and mark the index ready.
    pub fn finish_scan(&mut self, scan_gen: u64, seen: &HashSet<PathBuf>) -> bool {
        let mut changed = false;
        self.scan_floor = self.scan_floor.max(scan_gen);
        self.files.retain(|p, (g, v)| {
            if *g > scan_gen {
                return true;
            }
            if !seen.contains(p) {
                changed |= v.is_some();
                return false;
            }
            v.is_some()
        });
        if !self.ready {
            self.ready = true;
            changed = true;
        }
        changed
    }

    pub fn snapshot(&self) -> Arc<Index> {
        let notes = self
            .files
            .values()
            .filter_map(|(_, v)| v.as_ref())
            .flatten()
            .cloned()
            .collect();
        let folders = self
            .folders
            .iter()
            .filter(|(_, (_, on))| *on)
            .map(|(d, _)| d.clone())
            .collect();
        let index = Index::from_notes(self.root.clone(), notes, self.ready);
        Arc::new(index.with_folders(folders))
    }
}
