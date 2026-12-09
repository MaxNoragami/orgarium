use crate::{Config, Folder, Look, Query, Sources};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Home,
    Inbox,
    Notebook(PathBuf),
    View(usize),
}

#[derive(Clone, Debug)]
pub struct Tab {
    key: Key,
    user: Option<crate::Tab>,
}

#[derive(Clone, Copy)]
pub struct Note<'a> {
    pub path: &'a Path,
    pub notebook: Option<&'a Path>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    pub root: PathBuf,
    pub folder: PathBuf,
    pub inbox: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Name<'a> {
    Home,
    Text(String),
    Notebook(&'a Path),
}

impl Tab {
    pub const HOME: Tab = Tab {
        key: Key::Home,
        user: None,
    };

    fn notebook(root: PathBuf) -> Tab {
        let user = crate::Tab::Notebook {
            root: root.clone(),
            inbox: None,
            look: Look::default(),
        };
        Tab {
            key: Key::Notebook(root),
            user: Some(user),
        }
    }

    pub fn inbox(folder: Option<Folder>) -> Tab {
        let user = crate::Tab::View {
            query: Query {
                sources: Sources::Folders(folder.iter().cloned().collect()),
                filter: None,
            },
            inbox: folder,
            look: Look {
                name: Some("Inbox".to_owned()),
                theme: Some("warm".to_owned()),
            },
        };
        Tab {
            key: Key::Inbox,
            user: Some(user),
        }
    }

    pub fn of_config(at: usize, tab: crate::Tab) -> Tab {
        let key = match tab.root() {
            Some(root) => Key::Notebook(root.to_path_buf()),
            None => Key::View(at),
        };
        Tab {
            key,
            user: Some(tab),
        }
    }

    pub fn key(&self) -> &Key {
        &self.key
    }

    pub fn root(&self) -> Option<&Path> {
        self.key.root()
    }

    pub fn user(&self) -> Option<&crate::Tab> {
        self.user.as_ref()
    }

    pub fn shows(&self, note: Note, spine: &[Tab]) -> bool {
        let (Some(tab), Some(notebook)) = (&self.user, note.notebook) else {
            return false;
        };
        match tab {
            crate::Tab::Notebook { root, .. } => root == notebook,
            crate::Tab::View { query, .. } if query.filter.is_some() => false,
            crate::Tab::View { query, .. } => match &query.sources {
                Sources::Folders(folders) => folders
                    .iter()
                    .any(|f| f.notebook == notebook && note.path.starts_with(f.path())),
                Sources::All => spine.iter().any(|t| t.root() == Some(notebook)),
            },
        }
    }

    pub fn inbox_in(&self, spine: &[Tab]) -> Option<Folder> {
        let own = self.user.as_ref().and_then(crate::Tab::own_inbox);
        own.or_else(|| {
            let inbox = spine.iter().find(|t| t.key == Key::Inbox)?;
            inbox.user.as_ref()?.own_inbox()
        })
    }

    pub fn reach(&self, spine: &[Tab]) -> Option<Reach> {
        let folder = match self.user.as_ref()? {
            crate::Tab::Notebook { root, .. } => Folder {
                notebook: root.clone(),
                dir: PathBuf::new(),
            },
            crate::Tab::View { query, .. } => match (&query.sources, &query.filter) {
                (Sources::Folders(one), None) if one.len() == 1 => one[0].clone(),
                _ => return None,
            },
        };
        let inbox = self.inbox_in(spine)?;
        Some(Reach {
            root: folder.notebook.clone(),
            folder: folder.path(),
            inbox: inbox.path(),
        })
    }

    pub fn name(&self) -> Name<'_> {
        let Some(tab) = &self.user else {
            return Name::Home;
        };
        match (&tab.look().name, tab) {
            (Some(name), _) => Name::Text(name.clone()),
            (None, crate::Tab::Notebook { root, .. }) => Name::Notebook(root),
            (None, crate::Tab::View { query, .. }) => {
                Name::Text(query.filter.clone().unwrap_or_default())
            }
        }
    }

    pub fn borrows(&self, spine: &[Tab]) -> Option<Tab> {
        let Some(crate::Tab::View { query, .. }) = &self.user else {
            return None;
        };
        let one = match &query.sources {
            Sources::Folders(f) => f
                .first()
                .filter(|a| f.iter().all(|b| b.notebook == a.notebook)),
            Sources::All => None,
        };
        one.map(|folder| find(&Key::Notebook(folder.notebook.clone()), spine))
    }
}

impl Key {
    pub fn root(&self) -> Option<&Path> {
        match self {
            Key::Notebook(root) => Some(root),
            Key::Home | Key::Inbox | Key::View(_) => None,
        }
    }
}

pub fn lit(note: Note, from: Option<&Tab>, spine: &[Tab]) -> Tab {
    from.into_iter()
        .chain(spine)
        .find(|t| t.shows(note, spine))
        .cloned()
        .or_else(|| note.notebook.map(|n| Tab::notebook(n.to_path_buf())))
        .unwrap_or(Tab::HOME)
}

pub fn find(key: &Key, spine: &[Tab]) -> Tab {
    let on_spine = spine.iter().find(|t| t.key == *key).cloned();
    on_spine.unwrap_or_else(|| match key.root() {
        Some(root) => Tab::notebook(root.to_path_buf()),
        None => Tab::HOME,
    })
}

pub fn spine(config: &Config) -> Vec<Tab> {
    let inbox = Tab::inbox(config.inbox_folder());
    let tabs = config.tabs.iter().cloned().enumerate();
    let notebooks = tabs
        .map(|(at, t)| Tab::of_config(at, t))
        .filter(|t| t.root().is_some());
    [Tab::HOME, inbox].into_iter().chain(notebooks).collect()
}
