//! What a notebook covers: a folder, or one loose note, and in git the notes it does not ignore.
use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::path::{Path, PathBuf};

/// What a notebook covers.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Scope {
    /// A folder and the notes under it.
    Folder(PathBuf),
    /// One note on its own, in no notebook.
    Loose(PathBuf),
}

impl Scope {
    /// The notebook of `file`: the folder in `listed` that holds it, else its git repository when that holds
    /// no listed folder, else the note alone. Listed folders do not nest; if a config nests them anyway, the
    /// outermost holding the note wins, as the inner one is to become a view of it.
    pub fn for_note(file: &Path, listed: &[PathBuf]) -> Scope {
        let dir = file.parent().unwrap_or(Path::new(""));
        let in_list = dir.ancestors().filter(|d| listed.iter().any(|l| l == d));
        let repo = || repository(dir).filter(|r| !listed.iter().any(|l| l.starts_with(r)));
        match in_list.last().or_else(repo) {
            Some(root) => Scope::Folder(root.to_path_buf()),
            None => Scope::Loose(file.to_path_buf()),
        }
    }

    /// The folder links resolve from: the notebook's, or the loose note's own.
    pub fn root(&self) -> &Path {
        match self {
            Scope::Folder(root) => root,
            Scope::Loose(file) => file.parent().unwrap_or(Path::new("")),
        }
    }

    /// A filter by the scope alone, before a scan has read the ignore files.
    pub fn filter(&self) -> Filter {
        Filter {
            scope: self.clone(),
            rules: Vec::new(),
            git: false,
        }
    }

    /// Reads what the scope covers. Stops early once `cancelled`.
    pub fn scan(&self, mut cancelled: impl FnMut() -> bool) -> Scan {
        let mut filter = self.filter();
        let root = match self {
            Scope::Loose(file) => {
                let notes = if file.is_file() {
                    vec![file.clone()]
                } else {
                    Vec::new()
                };
                return Scan {
                    notes,
                    folders: Vec::new(),
                    filter,
                };
            }
            Scope::Folder(root) => root,
        };
        if let Some(repo) = repository(root) {
            filter.git = true;
            filter
                .rules
                .push(GitignoreBuilder::new(repo).build_global().0);
            filter.read_rules(repo, &repo.join(".git/info/exclude"));
            let above: Vec<_> = root
                .ancestors()
                .skip(1)
                .take_while(|d| d.starts_with(repo))
                .collect();
            for dir in above.into_iter().rev() {
                filter.read_rules(dir, &dir.join(".gitignore"));
            }
        }
        let (mut notes, mut folders) = (Vec::new(), Vec::new());
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            if cancelled() {
                break;
            }
            if filter.git {
                filter.read_rules(&dir, &dir.join(".gitignore"));
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let (path, Ok(kind)) = (entry.path(), entry.file_type()) else {
                    continue;
                };
                if !filter.covers(&path, kind.is_dir()) {
                    continue;
                }
                if kind.is_dir() {
                    folders.push(path.clone());
                    stack.push(path);
                } else {
                    notes.push(path);
                }
            }
        }
        notes.sort();
        folders.sort();
        Scan {
            notes,
            folders,
            filter,
        }
    }
}

/// What a scan found, sorted, and the filter for changes after it.
#[derive(Debug)]
pub struct Scan {
    pub notes: Vec<PathBuf>,
    /// Every folder under the root that the notebook covers, with notes or without.
    pub folders: Vec<PathBuf>,
    pub filter: Filter,
}

/// Which paths a scanned notebook covers, so its watcher skips the rest.
#[derive(Clone, Debug)]
pub struct Filter {
    scope: Scope,
    /// Ignore files from the shallowest folder down, so a deeper one overrides.
    rules: Vec<Gitignore>,
    git: bool,
}

impl Filter {
    /// True if `path` is an `.org` file or a folder under the root, not hidden, and not ignored.
    pub fn covers(&self, path: &Path, is_dir: bool) -> bool {
        let root = match &self.scope {
            Scope::Loose(file) => return path == file,
            Scope::Folder(root) => root,
        };
        let Ok(rel) = path.strip_prefix(root) else {
            return false;
        };
        let hidden = rel.iter().any(|c| c.to_string_lossy().starts_with('.'));
        let note = is_dir || path.extension().is_some_and(|e| e == "org");
        !hidden && note && !self.ignored(path, is_dir)
    }

    /// True if `path` is an ignore file the notebook follows, so a change to it means scanning again.
    pub fn is_rule(&self, path: &Path) -> bool {
        self.git
            && path.file_name().is_some_and(|n| n == ".gitignore")
            && path.starts_with(self.scope.root())
    }

    /// As git decides: a path in an ignored folder stays ignored, whatever a deeper rule says.
    fn ignored(&self, path: &Path, is_dir: bool) -> bool {
        let root = self.scope.root();
        let dirs: Vec<&Path> = path
            .ancestors()
            .skip(1)
            .take_while(|d| *d != root)
            .collect();
        dirs.into_iter().rev().any(|d| self.matched(d, true)) || self.matched(path, is_dir)
    }

    /// Whether the deepest rule about `path` itself ignores it. An ignore file speaks only of what is inside its folder.
    fn matched(&self, path: &Path, is_dir: bool) -> bool {
        let inside = |r: &&Gitignore| path.starts_with(r.path()) && path != r.path();
        for rules in self.rules.iter().rev().filter(inside) {
            match rules.matched(path, is_dir) {
                Match::Ignore(_) => return true,
                Match::Whitelist(_) => return false,
                Match::None => {}
            }
        }
        false
    }

    fn read_rules(&mut self, dir: &Path, file: &Path) {
        if !file.is_file() {
            return;
        }
        let mut builder = GitignoreBuilder::new(dir);
        builder.add(file);
        if let Ok(rules) = builder.build()
            && !rules.is_empty()
        {
            self.rules.push(rules);
        }
    }
}

/// The root of the git repository holding `dir`, if any.
fn repository(dir: &Path) -> Option<&Path> {
    dir.ancestors().find(|d| d.join(".git").exists())
}
