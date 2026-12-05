//! The dashboard's notebooks: those `config.toml` lists, by name and folder, and listing one more.
use super::registry::{config_file, listed, names, read_listed_in, set_listed};
use super::shown;
use gpui::{App, Task};
use runtime::ListedNotebook;
use std::path::PathBuf;
use ui_kit::{Column, Row};

pub(super) fn columns() -> Vec<Column> {
    vec![Column::fill("Name"), Column::fixed("Folder", 360.)]
}

/// One row a listed notebook, sorted by the text of `column`, last first when asked.
pub(super) fn rows(sort: Option<(usize, bool)>, cx: &App) -> Vec<Row> {
    let (names, home) = (names(cx), shown::home());
    let row = |root: &PathBuf| Row {
        id: runtime::encode_path(root).into(),
        cells: vec![
            shown::notebook(root, &names, home.as_deref()).into(),
            shown::folder(root, home.as_deref()).into(),
        ],
        children: Vec::new(),
    };
    let mut rows: Vec<Row> = listed(cx).iter().map(row).collect();
    let (column, last_first) = sort.unwrap_or((0, false));
    let text = |r: &Row| match &r.cells[column] {
        ui_kit::Cell::Text(t) => t.to_lowercase(),
        ui_kit::Cell::Tags(_) => String::new(),
    };
    rows.sort_by(|a, b| {
        let order = text(a).cmp(&text(b));
        if last_first { order.reverse() } else { order }
    });
    rows
}

/// List `folder` in `config.toml`, then read the config again. The folder with symbolic links resolved, once done.
pub(super) fn list_folder(folder: PathBuf, cx: &mut App) -> Task<Result<PathBuf, String>> {
    let file = config_file(cx);
    let added = runtime::spawn_io(cx, move || {
        let file = file.ok_or("no folder for config.toml")?;
        file.add_notebook(&folder).map_err(|e| e.to_string())?;
        let root = folder.canonicalize().map_err(|e| e.to_string())?;
        Ok::<(PathBuf, Vec<ListedNotebook>), String>((root, read_listed_in(Some(file))))
    });
    cx.spawn(async move |cx| {
        let (root, listed) = added.await?;
        cx.update(|cx| set_listed(listed, cx));
        Ok(root)
    })
}

/// Give the listed notebook in `root` the name `name`, or none, in `config.toml`, then read the config again.
pub(super) fn rename(
    root: PathBuf,
    name: Option<String>,
    cx: &mut App,
) -> Task<Result<(), String>> {
    edit_config(cx, move |file| {
        file.set_name(&root, name.as_deref()).map(drop)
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
        Ok::<_, String>(read_listed_in(Some(file)))
    });
    cx.spawn(async move |cx| {
        let listed = edited.await?;
        cx.update(|cx| set_listed(listed, cx));
        Ok(())
    })
}
