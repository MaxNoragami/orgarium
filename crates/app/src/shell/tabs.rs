//! The spine's tabs: Home, built in, then the config's, and which one a note lights.
use super::registry::config_tabs;
use gpui::App;
use note_page::theme::{self, Theme};
use runtime::{Look, Sources};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub(super) enum Tab {
    Home,
    User(runtime::Tab),
}

// A notebook's tab stays the same tab when its name or theme changes, as the drawer and the page hold on to it.
impl PartialEq for Tab {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Tab::User(a), Tab::User(b)) => match (a.root(), b.root()) {
                (Some(a), Some(b)) => a == b,
                _ => a == b,
            },
            _ => matches!((self, other), (Tab::Home, Tab::Home)),
        }
    }
}
impl Eq for Tab {}

/// A note, by its path and its notebook's root.
#[derive(Clone, Copy)]
pub(super) struct Note<'a> {
    pub path: &'a Path,
    pub notebook: Option<&'a Path>,
}

impl Tab {
    /// A notebook's tab with nothing set.
    pub(super) fn notebook(root: PathBuf) -> Tab {
        Tab::User(runtime::Tab::Notebook {
            root,
            inbox: None,
            look: Look::default(),
        })
    }

    /// The root of the notebook a notebook's tab shows.
    pub(super) fn root(&self) -> Option<&Path> {
        match self {
            Tab::User(tab) => tab.root(),
            Tab::Home => None,
        }
    }

    /// Home lights only the notes no other tab shows. A saved filter keeps nothing yet.
    pub(super) fn shows(&self, note: Note, spine: &[Tab]) -> bool {
        let Tab::User(tab) = self else {
            return false;
        };
        let Some(notebook) = note.notebook else {
            return false;
        };
        match tab {
            runtime::Tab::Notebook { root, .. } => root == notebook,
            runtime::Tab::View { query, .. } if query.filter.is_some() => false,
            runtime::Tab::View { query, .. } => match &query.sources {
                Sources::Folders(folders) => folders
                    .iter()
                    .any(|f| f.notebook == notebook && note.path.starts_with(f.path())),
                Sources::All => spine.iter().any(|t| t.root() == Some(notebook)),
            },
        }
    }

    /// The theme the config names, else a notebook's by its folder's name, and a view's its notebook's.
    pub(super) fn theme(&self, spine: &[Tab]) -> Theme {
        let Tab::User(tab) = self else {
            return Theme::warm();
        };
        let named = tab.look().theme.as_deref().and_then(theme::named);
        named.unwrap_or_else(|| match tab {
            runtime::Tab::Notebook { root, .. } => {
                let folder = root.file_name().map(|n| n.to_string_lossy());
                theme::for_folder(&folder.unwrap_or_default())
            }
            runtime::Tab::View { query, look, .. } => {
                let one = match &query.sources {
                    Sources::Folders(f) => f
                        .first()
                        .filter(|a| f.iter().all(|b| b.notebook == a.notebook)),
                    Sources::All => None,
                };
                match one {
                    Some(folder) => of_notebook(&folder.notebook, spine).theme(spine),
                    None => theme::for_folder(look.name.as_deref().unwrap_or_default()),
                }
            }
        })
    }
}

/// The tab `note` lights: the one it was opened from when that shows it, else the first down `spine` that does, else
/// its own notebook's (the tab a git notebook gets for the session), else Home.
pub(super) fn lit(note: Note, from: Option<&Tab>, spine: &[Tab]) -> Tab {
    from.into_iter()
        .chain(spine)
        .find(|t| t.shows(note, spine))
        .cloned()
        .or_else(|| note.notebook.map(|n| Tab::notebook(n.to_path_buf())))
        .unwrap_or(Tab::Home)
}

/// The tab of the notebook at `root` on `spine`, else one for the session.
pub(super) fn of_notebook(root: &Path, spine: &[Tab]) -> Tab {
    let on_spine = spine.iter().find(|t| t.root() == Some(root));
    on_spine
        .cloned()
        .unwrap_or_else(|| Tab::notebook(root.to_path_buf()))
}

/// Home, then the config's notebook tabs. Views are held but not shown yet.
pub(super) fn spine(cx: &App) -> Vec<Tab> {
    let config = config_tabs(cx);
    let notebooks = config.iter().filter(|t| t.root().is_some()).cloned();
    std::iter::once(Tab::Home)
        .chain(notebooks.map(Tab::User))
        .collect()
}
