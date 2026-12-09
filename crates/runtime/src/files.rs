//! Disk file operations for notes and folders: create, rename/move, trash, and closed-file rewrites.
use crate::io::{compare_and_write, hash_bytes, rename_with_retry};
use crate::path::CanonicalPath;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Fails if `to` exists, unless only the case differs.
pub fn rename_no_overwrite(from: &Path, to: &Path) -> io::Result<()> {
    check_free(from, to)?;
    rename_with_retry(from, to)
}

/// Fails if `to` exists, unless it is `from` with only the case changed.
pub fn check_free(from: &Path, to: &Path) -> io::Result<()> {
    let same = from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
    if to.exists() && !same {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} is there already", name(to)),
        ));
    }
    Ok(())
}

/// Creates a note named `raw` (adding `.org` if missing) in `dir`, made if it is not there, with a matching
/// `#+title:` line. Fails without overwriting if a file of that name already exists.
pub fn create_named_note(dir: &Path, raw: &str) -> Result<(PathBuf, String), String> {
    let path = notebook::renamed_path(&dir.join("_"), raw, true)?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let title = notebook::stem(&path);
    let content = notebook::new_note_content(&title);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => format!("{} is there already", name(&path)),
            _ => e.to_string(),
        })?;
    file.write_all(content.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|e| e.to_string())?;
    Ok((path, content))
}

/// Creates `Untitled.org` (or `Untitled N.org`) in `dir` with a matching `#+title:` line.
pub fn create_untitled_note(dir: &Path) -> io::Result<(PathBuf, String)> {
    let mut created_content = String::new();
    let path = first_free(dir, "Untitled", ".org", |path, stem| {
        let content = notebook::new_note_content(stem);
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        created_content = content;
        Ok(())
    })?;
    Ok((path, created_content))
}

/// Creates `Untitled folder` in `dir`, or `Untitled folder N` if taken.
pub fn create_folder(dir: &Path) -> io::Result<PathBuf> {
    first_free(dir, "Untitled folder", "", |path, _| fs::create_dir(path))
}

/// Runs `create` on `stem` + `ext` in `dir`, then on `stem 2` + `ext` and on, until one is not taken.
fn first_free(
    dir: &Path,
    stem: &str,
    ext: &str,
    mut create: impl FnMut(&Path, &str) -> io::Result<()>,
) -> io::Result<PathBuf> {
    for n in 1.. {
        let label = match n {
            1 => stem.to_owned(),
            n => format!("{stem} {n}"),
        };
        let path = dir.join(format!("{label}{ext}"));
        match create(&path, &label) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!("a free name comes before the numbers run out")
}

/// Moves `path` to the OS trash, or into `bin` when a test sets one.
pub fn to_trash(path: &Path, bin: Option<&Path>) -> Result<(), String> {
    match bin {
        Some(bin) => fs::rename(path, bin.join(name(path))).map_err(|e| e.to_string()),
        None => trash::delete(path).map_err(|e| e.to_string()),
    }
}

/// Update `#+title:` of a closed note on disk via hash-checked atomic write.
pub fn rewrite_closed_title(path: &Path, new_title: &str) -> io::Result<Option<String>> {
    let src = fs::read_to_string(path)?;
    let edits = notebook::set_title_edits(&src, new_title);
    if edits.is_empty() {
        return Ok(None);
    }
    let hash = hash_bytes(src.as_bytes());
    let updated = notebook::apply_edits(&src, &edits);
    let canon = CanonicalPath::resolve(path)?;
    match compare_and_write(&canon, Some(hash), &updated)? {
        Ok(_) => Ok(Some(updated)),
        Err(_) => Err(io::Error::other("file changed on disk while renaming")),
    }
}

/// Rewrite affected `file:` links in closed notes `(old_path, new_path_on_disk)` after moving `from` to `to`.
/// Returns `(new_path, updated_text)` for each note that actually changed.
pub fn rewrite_closed_links(
    notes: Vec<(PathBuf, PathBuf)>,
    from: &Path,
    to: &Path,
    home: Option<&Path>,
) -> Vec<(PathBuf, String)> {
    let mut rewritten = Vec::new();
    for (old_path, new_path) in notes {
        let Ok(src) = fs::read_to_string(&new_path) else {
            continue;
        };
        let edits = notebook::rewrite_links_edits(&src, &old_path, from, to, home);
        if edits.is_empty() {
            continue;
        }
        let hash = hash_bytes(src.as_bytes());
        let updated = notebook::apply_edits(&src, &edits);
        let canon = CanonicalPath::from_resolved(new_path.clone());
        if matches!(compare_and_write(&canon, Some(hash), &updated), Ok(Ok(_))) {
            rewritten.push((new_path, updated));
        }
    }
    rewritten
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}
