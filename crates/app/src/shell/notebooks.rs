//! The tabs `config.toml` lists: reading them, adding a notebook's, and taking one off.
use super::registry::{config_file, set_tabs};
use gpui::{App, Task};
use runtime::{Config, ConfigFile, Folder, Query, Sources, Tab};
use std::path::PathBuf;

pub fn read_config() -> Config {
    read_config_in(ConfigFile::user())
}

pub(super) fn read_config_in(file: Option<ConfigFile>) -> Config {
    let Some(file) = file else {
        return Config::default();
    };
    let config = match file.load() {
        Ok(config) => config,
        Err(e) => {
            crate::report(e);
            return Config::default();
        }
    };
    for problem in &config.problems {
        crate::report(format!("config.toml: {problem}"));
    }
    let tabs: Vec<Tab> = config.tabs.into_iter().filter_map(checked).collect();
    let inbox = config.inbox.map(|w| inside_a_notebook(w, &tabs));
    Config {
        tabs,
        inbox: inbox.flatten(),
        problems: Vec::new(),
        ..config
    }
}

fn inside_a_notebook(written: PathBuf, tabs: &[Tab]) -> Option<PathBuf> {
    let inbox = runtime::canonicalize(&written).unwrap_or(written);
    if tabs
        .iter()
        .filter_map(Tab::root)
        .any(|r| inbox.starts_with(r))
    {
        return Some(inbox);
    }
    crate::report(format!(
        "config.toml: inbox {} is not inside a notebook with a tab, so the Inbox is inbox/ in the first one",
        inbox.display()
    ));
    None
}

fn checked(tab: Tab) -> Option<Tab> {
    if let Some(theme) = &tab.look().theme
        && note_page::theme::named(theme).is_none()
    {
        crate::report(format!(
            "config.toml: {}: theme {theme:?} is not one of {}",
            label(&tab),
            note_page::theme::names().join(", ")
        ));
    }
    resolved(tab)
}

fn label(tab: &Tab) -> String {
    match (tab, &tab.look().name) {
        (Tab::Notebook { root, .. }, _) => root.display().to_string(),
        (Tab::View { .. }, Some(name)) => name.clone(),
        (Tab::View { query, .. }, None) => query.filter.clone().unwrap_or_default(),
    }
}

/// `tab` with symbolic links resolved in its notebooks' roots; none if a notebook's tab's folder is not there.
fn resolved(tab: Tab) -> Option<Tab> {
    let folder = |f: Folder| Folder {
        notebook: runtime::canonicalize(&f.notebook).unwrap_or(f.notebook),
        ..f
    };
    Some(match tab {
        Tab::Notebook { root, inbox, look } => Tab::Notebook {
            root: runtime::canonicalize(&root).ok()?,
            inbox: inbox.map(folder),
            look,
        },
        Tab::View { query, inbox, look } => Tab::View {
            query: Query {
                sources: match query.sources {
                    Sources::Folders(f) => Sources::Folders(f.into_iter().map(folder).collect()),
                    Sources::All => Sources::All,
                },
                ..query
            },
            inbox: inbox.map(folder),
            look,
        },
    })
}

/// List `folder` in `config.toml`, then read the config again. The folder with symbolic links resolved, once done.
pub(super) fn list_folder(folder: PathBuf, cx: &mut App) -> Task<Result<PathBuf, String>> {
    let file = config_file(cx);
    let added = runtime::spawn_io(cx, move || {
        let file = file.ok_or("no folder for config.toml")?;
        file.add_notebook(&folder).map_err(|e| e.to_string())?;
        let root = runtime::canonicalize(&folder).map_err(|e| e.to_string())?;
        Ok::<(PathBuf, Config), String>((root, read_config_in(Some(file))))
    });
    cx.spawn(async move |cx| {
        let (root, config) = added.await?;
        cx.update(|cx| set_tabs(config.tabs, config.inbox, cx));
        Ok(root)
    })
}

/// Take the notebook in `root` off `config.toml`, then read the config again. Its folder stays as it is.
pub(super) fn unlist(root: PathBuf, cx: &mut App) -> Task<Result<(), String>> {
    edit_config(cx, move |file| file.remove_notebook(&root).map(drop))
}

fn edit_config(
    cx: &mut App,
    edit: impl FnOnce(&runtime::ConfigFile) -> std::io::Result<()> + Send + 'static,
) -> Task<Result<(), String>> {
    let file = config_file(cx);
    let edited = runtime::spawn_io(cx, move || {
        let file = file.ok_or("no folder for config.toml")?;
        edit(&file).map_err(|e| e.to_string())?;
        Ok::<_, String>(read_config_in(Some(file)))
    });
    cx.spawn(async move |cx| {
        let config = edited.await?;
        cx.update(|cx| set_tabs(config.tabs, config.inbox, cx));
        Ok(())
    })
}
