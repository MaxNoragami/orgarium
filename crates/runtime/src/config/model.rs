use super::nest::{Nested, resolve_folder};
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    pub new_notebooks: Option<PathBuf>,
    pub inbox: Option<Folder>,
    pub tabs: Vec<Tab>,
    pub listed_notebooks: Vec<PathBuf>,
    pub problems: Vec<Problem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tab {
    Notebook {
        root: PathBuf,
        inbox: Option<Folder>,
        look: Look,
    },
    View {
        query: Query,
        inbox: Option<Folder>,
        look: Look,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub name: Option<String>,
    pub theme: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    pub sources: Sources,
    pub filter: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sources {
    Folders(Vec<Folder>),
    All,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub notebook: PathBuf,
    pub dir: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Nested(Nested),
    Tab { n: usize, why: String },
    Inbox(PathBuf),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Nested(pair) => pair.fmt(f),
            Problem::Tab { n, why } => write!(f, "tab {n}: {why}"),
            Problem::Inbox(path) => write!(f, "inbox {path:?} is not inside any notebook"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removal {
    pub tab: Tab,
    pub views_gone: Vec<Tab>,
    pub views_changed: Vec<(Tab, Tab)>,
    pub inbox_moves: bool,
}

impl Folder {
    pub fn path(&self) -> PathBuf {
        self.notebook.join(&self.dir)
    }
}

impl Tab {
    pub fn root(&self) -> Option<&Path> {
        match self {
            Tab::Notebook { root, .. } => Some(root),
            Tab::View { .. } => None,
        }
    }

    pub fn look(&self) -> &Look {
        match self {
            Tab::Notebook { look, .. } | Tab::View { look, .. } => look,
        }
    }

    pub fn own_inbox(&self) -> Option<Folder> {
        match self {
            Tab::Notebook { root, inbox, .. } => inbox.clone().or_else(|| {
                Some(Folder {
                    notebook: root.clone(),
                    dir: PathBuf::new(),
                })
            }),
            Tab::View { inbox, .. } => inbox.clone(),
        }
    }
}

impl Config {
    pub fn notebooks(&self) -> impl Iterator<Item = &Path> {
        self.tabs.iter().filter_map(Tab::root)
    }

    pub fn inbox_folder(&self) -> Option<Folder> {
        let tracked = |f: &Folder| self.notebooks().any(|r| r == f.notebook);
        self.inbox.clone().filter(tracked).or_else(|| {
            Some(Folder {
                notebook: self.notebooks().next()?.to_path_buf(),
                dir: PathBuf::from("inbox"),
            })
        })
    }
}

pub(super) fn inside(path: &Path, root: &Path) -> bool {
    resolve_folder(path).starts_with(resolve_folder(root))
}
