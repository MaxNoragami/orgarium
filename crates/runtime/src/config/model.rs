use super::nest::{Nested, resolve_folder};
use std::fmt;
use std::path::{Path, PathBuf};

/// Paths have `~` expanded, start from the config's folder, and have `.` and `..` resolved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    /// Where New notebook makes folders.
    pub new_notebooks: Option<PathBuf>,
    pub inbox: Option<PathBuf>,
    pub tabs: Vec<Tab>,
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
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Nested(pair) => pair.fmt(f),
            Problem::Tab { n, why } => write!(f, "tab {n}: {why}"),
        }
    }
}

/// A notebook tab, as the app takes them until the shell holds tabs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedNotebook {
    pub path: PathBuf,
    pub name: Option<String>,
    pub theme: Option<String>,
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
    /// None: the tab writes into the app's Inbox.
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
    pub fn notebooks(&self) -> Vec<ListedNotebook> {
        self.tabs
            .iter()
            .filter_map(|t| match t {
                Tab::Notebook { root, look, .. } => Some(ListedNotebook {
                    path: root.clone(),
                    name: look.name.clone(),
                    theme: look.theme.clone(),
                }),
                Tab::View { .. } => None,
            })
            .collect()
    }
}

pub(super) fn inside(path: &Path, root: &Path) -> bool {
    resolve_folder(path).starts_with(resolve_folder(root))
}
