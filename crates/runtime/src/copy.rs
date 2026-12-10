use crate::files::first_free;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Copied {
    pub to: PathBuf,
    pub folders: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
}

fn stem_and_ext(from: &Path) -> (String, String) {
    let name = from
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match (from.is_file(), name.rfind('.')) {
        (true, Some(dot)) if dot > 0 => {
            let (stem, ext) = name.split_at(dot);
            (stem.to_owned(), ext.to_owned())
        }
        _ => (name, String::new()),
    }
}

pub fn free_name(dir: &Path, from: &Path) -> io::Result<PathBuf> {
    let (stem, ext) = stem_and_ext(from);
    first_free(dir, &stem, &ext, |path, _| match path.symlink_metadata() {
        Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    })
    .map(|(path, ())| path)
}

pub fn copy_free(from: &Path, dir: &Path, home: Option<&Path>) -> io::Result<Copied> {
    let (stem, ext) = stem_and_ext(from);
    let folder = from.is_dir();
    let (to, ()) = first_free(dir, &stem, &ext, |path, _| match folder {
        true => fs::create_dir(path),
        false => write_new(path, &copied_bytes(from, (from, path), home)?),
    })?;
    let mut made = Copied {
        to: to.clone(),
        ..Copied::default()
    };
    if !folder {
        made.files.push(to);
        return Ok(made);
    }
    made.folders.push(to.clone());
    if let Err(e) = copy_inside(from, &to, (from, &to), home, &mut made) {
        unmake(&made);
        return Err(e);
    }
    Ok(made)
}

fn unmake(made: &Copied) {
    for file in &made.files {
        _ = fs::remove_file(file);
    }
    for folder in made.folders.iter().rev() {
        _ = fs::remove_dir(folder);
    }
}

fn copy_inside(
    dir: &Path,
    into: &Path,
    moved: (&Path, &Path),
    home: Option<&Path>,
    made: &mut Copied,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let (src, dst) = (entry.path(), into.join(entry.file_name()));
        if src.is_dir() {
            fs::create_dir(&dst)?;
            made.folders.push(dst.clone());
            copy_inside(&src, &dst, moved, home, made)?;
        } else {
            write_new(&dst, &copied_bytes(&src, moved, home)?)?;
            made.files.push(dst);
        }
    }
    Ok(())
}

fn copied_bytes(
    src: &Path,
    (from, to): (&Path, &Path),
    home: Option<&Path>,
) -> io::Result<Vec<u8>> {
    let bytes = fs::read(src)?;
    if src.extension().is_none_or(|e| e != "org") {
        return Ok(bytes);
    }
    let text = match String::from_utf8(bytes) {
        Ok(text) => new_ids(&text),
        Err(e) => return Ok(e.into_bytes()),
    };
    let edits = notebook::rewrite_links_edits(&text, src, from, to, home);
    Ok(notebook::apply_edits(&text, &edits).into_bytes())
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    if written.is_err() {
        drop(file);
        _ = fs::remove_file(path);
    }
    written
}

pub fn new_ids(text: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| {
            let body = line.trim_start();
            let indent = &line[..line.len() - body.len()];
            let key = body.get(..4).filter(|k| k.eq_ignore_ascii_case(":ID:"));
            match key {
                Some(key) => {
                    let end = &line[line.trim_end_matches(['\n', '\r']).len()..];
                    format!("{indent}{key} {}{end}", uuid::Uuid::new_v4())
                }
                None => line.to_owned(),
            }
        })
        .collect()
}
