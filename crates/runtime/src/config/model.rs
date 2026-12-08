use super::nest::Nested;
use std::fmt;
use std::path::{Path, PathBuf};

/// What the config says. Paths have `~` expanded, start from the config's folder, and have `.` and `..` resolved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    /// The `notebooks` key: where New notebook makes folders.
    pub notebooks_folder: Option<PathBuf>,
    pub inbox: Option<PathBuf>,
    pub tabs: Vec<Tab>,
    pub problems: Vec<Problem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tab {
    Notebook { root: PathBuf, look: Look },
    View(View),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub name: Option<String>,
    pub theme: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub sources: Sources,
    pub folder: Option<Place>,
    pub filter: Option<String>,
    /// The `place` key, else the folder.
    pub place: Option<Place>,
    pub look: Look,
}

/// Each notebook is named by its tab's root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sources {
    Notebooks(Vec<PathBuf>),
    All,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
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
    pub views_gone: Vec<View>,
    /// Each view before and after.
    pub views_changed: Vec<(View, View)>,
    pub inbox_moves: bool,
}

impl Config {
    pub fn notebooks(&self) -> Vec<ListedNotebook> {
        self.tabs
            .iter()
            .filter_map(|t| match t {
                Tab::Notebook { root, look } => Some(ListedNotebook {
                    path: root.clone(),
                    name: look.name.clone(),
                    theme: look.theme.clone(),
                }),
                Tab::View(_) => None,
            })
            .collect()
    }

    /// The views reading without `root` changes, by index, with what is left of each.
    pub(super) fn cascade(&self, root: &Path) -> Vec<(usize, Option<View>)> {
        let mut out = Vec::new();
        for (i, tab) in self.tabs.iter().enumerate() {
            let Tab::View(view) = tab else { continue };
            let after = view.without(root);
            if after.as_ref() != Some(view) {
                out.push((i, after));
            }
        }
        out
    }
}

impl View {
    fn without(&self, root: &Path) -> Option<View> {
        let sources = match &self.sources {
            Sources::All => Sources::All,
            Sources::Notebooks(roots) => {
                let left: Vec<_> = roots
                    .iter()
                    .filter(|r| r.as_path() != root)
                    .cloned()
                    .collect();
                if left.is_empty() {
                    return None;
                }
                Sources::Notebooks(left)
            }
        };
        let folder = self.folder.clone().filter(|p| p.notebook != root);
        if folder.is_none() && self.filter.is_none() {
            return None;
        }
        let place = match &self.place {
            Some(p) if p.notebook == root => folder.clone(),
            place => place.clone(),
        };
        Some(View {
            sources,
            folder,
            place,
            ..self.clone()
        })
    }
}
