//! The spine's tabs: Home and the Inbox, built in, then the config's, and which one a note lights.
use super::registry::{config_inbox, config_tabs};
use gpui::App;
use note_page::theme::{self, Theme};
use runtime::{Folder, Look, Query, Sources};
use std::path::{Path, PathBuf};

/// A view is known by its place in the config until it has an identity of its own.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Home,
    Inbox,
    Notebook(PathBuf),
    View(usize),
}

#[derive(Clone, Debug)]
pub(super) struct Tab {
    key: Key,
    user: Option<runtime::Tab>,
}

#[derive(Clone, Copy)]
pub(super) struct Note<'a> {
    pub path: &'a Path,
    pub notebook: Option<&'a Path>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Reach {
    pub root: PathBuf,
    pub folder: PathBuf,
    pub inbox: PathBuf,
}

impl Tab {
    pub(super) const HOME: Tab = Tab {
        key: Key::Home,
        user: None,
    };

    fn notebook(root: PathBuf) -> Tab {
        let user = runtime::Tab::Notebook {
            root: root.clone(),
            inbox: None,
            look: Look::default(),
        };
        Tab {
            key: Key::Notebook(root),
            user: Some(user),
        }
    }

    pub(super) fn inbox(folder: Option<Folder>) -> Tab {
        let user = folder.map(|f| runtime::Tab::View {
            query: Query {
                sources: Sources::Folders(vec![f.clone()]),
                filter: None,
            },
            inbox: Some(f),
            look: Look::default(),
        });
        Tab {
            key: Key::Inbox,
            user,
        }
    }

    pub(super) fn of_config(at: usize, tab: runtime::Tab) -> Tab {
        let key = match tab.root() {
            Some(root) => Key::Notebook(root.to_path_buf()),
            None => Key::View(at),
        };
        Tab {
            key,
            user: Some(tab),
        }
    }

    pub(super) fn key(&self) -> &Key {
        &self.key
    }

    pub(super) fn root(&self) -> Option<&Path> {
        self.key.root()
    }

    /// Home lights only the notes no other tab shows, so it shows none. A saved filter keeps nothing until filters
    /// have a meaning.
    pub(super) fn shows(&self, note: Note, spine: &[Tab]) -> bool {
        let (Some(tab), Some(notebook)) = (&self.user, note.notebook) else {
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

    pub(super) fn inbox_in(&self, spine: &[Tab]) -> Option<Folder> {
        let own = self.user.as_ref().and_then(runtime::Tab::own_inbox);
        own.or_else(|| {
            let inbox = spine.iter().find(|t| t.key == Key::Inbox)?;
            inbox.user.as_ref()?.own_inbox()
        })
    }

    pub(super) fn reach(&self, spine: &[Tab]) -> Option<Reach> {
        let folder = match (&self.key, &self.user) {
            (Key::Notebook(root), _) => Folder {
                notebook: root.clone(),
                dir: PathBuf::new(),
            },
            (Key::Inbox, Some(tab)) => tab.own_inbox()?,
            _ => return None,
        };
        let inbox = self.inbox_in(spine)?;
        Some(Reach {
            root: folder.notebook.clone(),
            folder: folder.path(),
            inbox: inbox.path(),
        })
    }

    /// A view without a theme draws in its notebook's.
    pub(super) fn theme(&self, spine: &[Tab]) -> Theme {
        let Some(tab) = self.user.as_ref().filter(|_| self.key != Key::Inbox) else {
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
                    Some(folder) => {
                        let key = Key::Notebook(folder.notebook.clone());
                        find(&key, spine).theme(spine)
                    }
                    None => theme::for_folder(look.name.as_deref().unwrap_or_default()),
                }
            }
        })
    }
}

impl Key {
    pub(super) fn root(&self) -> Option<&Path> {
        match self {
            Key::Notebook(root) => Some(root),
            Key::Home | Key::Inbox | Key::View(_) => None,
        }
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
        .unwrap_or(Tab::HOME)
}

/// A notebook off the spine, removed or a session's, still has its own tab; a view off it falls back to Home.
pub(super) fn find(key: &Key, spine: &[Tab]) -> Tab {
    let on_spine = spine.iter().find(|t| t.key == *key).cloned();
    on_spine.unwrap_or_else(|| match key.root() {
        Some(root) => Tab::notebook(root.to_path_buf()),
        None => Tab::HOME,
    })
}

pub(super) fn inbox_folder(written: Option<&Path>, tabs: &[runtime::Tab]) -> Option<Folder> {
    let mut roots = tabs.iter().filter_map(runtime::Tab::root);
    let holding = written.and_then(|w| {
        let root = tabs
            .iter()
            .filter_map(runtime::Tab::root)
            .find(|r| w.starts_with(r))?;
        Some(Folder {
            notebook: root.to_path_buf(),
            dir: w.strip_prefix(root).ok()?.to_path_buf(),
        })
    });
    holding.or_else(|| {
        Some(Folder {
            notebook: roots.next()?.to_path_buf(),
            dir: PathBuf::from("inbox"),
        })
    })
}

/// Views are held but not shown yet.
pub(super) fn spine(cx: &App) -> Vec<Tab> {
    let config = config_tabs(cx);
    let inbox = Tab::inbox(inbox_folder(config_inbox(cx).as_deref(), &config));
    let tabs = config.iter().cloned().enumerate();
    let notebooks = tabs
        .map(|(at, t)| Tab::of_config(at, t))
        .filter(|t| t.root().is_some());
    [Tab::HOME, inbox].into_iter().chain(notebooks).collect()
}
