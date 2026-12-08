//! The notebooks `config.toml` lists: listing one more, and taking one off.
use super::registry::{config_file, read_listed_in, set_listed};
use gpui::{App, Task};
use runtime::ListedNotebook;
use std::path::PathBuf;

/// List `folder` in `config.toml`, then read the config again. The folder with symbolic links resolved, once done.
pub(super) fn list_folder(folder: PathBuf, cx: &mut App) -> Task<Result<PathBuf, String>> {
    let file = config_file(cx);
    let added = runtime::spawn_io(cx, move || {
        let file = file.ok_or("no folder for config.toml")?;
        file.add_notebook(&folder).map_err(|e| e.to_string())?;
        let root = runtime::canonicalize(&folder).map_err(|e| e.to_string())?;
        Ok::<(PathBuf, Vec<ListedNotebook>), String>((root, read_listed_in(Some(file))))
    });
    cx.spawn(async move |cx| {
        let (root, listed) = added.await?;
        cx.update(|cx| set_listed(listed, cx));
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
        Ok::<_, String>(read_listed_in(Some(file)))
    });
    cx.spawn(async move |cx| {
        let listed = edited.await?;
        cx.update(|cx| set_listed(listed, cx));
        Ok(())
    })
}
