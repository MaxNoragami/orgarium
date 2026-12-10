use crate::files::first_free;
use std::fs::{self, FileType, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Copied {
    pub to: PathBuf,
    pub folders: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
    pub links: Vec<PathBuf>,
}

impl Copied {
    fn record(&mut self, made: Made, path: PathBuf) {
        match made {
            Made::File => self.files.push(path),
            Made::Folder => self.folders.push(path),
            #[cfg(unix)]
            Made::Link => self.links.push(path),
            #[cfg(not(unix))]
            Made::Skipped => {}
        }
    }
}

#[derive(Clone, Copy)]
struct Links<'a> {
    from: &'a Path,
    to: &'a Path,
    home: Option<&'a Path>,
}

#[derive(Clone, Copy, PartialEq)]
enum Made {
    File,
    Folder,
    #[cfg(unix)]
    Link,
    #[cfg(not(unix))]
    Skipped,
}

pub(crate) fn stem_and_ext(from: &Path) -> (String, String) {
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
    copy_to(from, home, |make| {
        first_free(dir, &stem, &ext, |path, _| make(path))
    })
}

pub fn copy_as(from: &Path, to: &Path, home: Option<&Path>) -> io::Result<Copied> {
    copy_to(from, home, |make| Ok((to.to_path_buf(), make(to)?)))
}

type Make<'a> = &'a mut dyn FnMut(&Path) -> io::Result<Made>;

fn copy_to(
    from: &Path,
    home: Option<&Path>,
    place: impl FnOnce(Make) -> io::Result<(PathBuf, Made)>,
) -> io::Result<Copied> {
    let kind = from.symlink_metadata()?.file_type();
    let (to, top) = place(&mut |path| match copy_entry(
        from,
        path,
        kind,
        Links {
            from,
            to: path,
            home,
        },
    )? {
        #[cfg(not(unix))]
        Made::Skipped => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Links are not copied",
        )),
        made => Ok(made),
    })?;
    let mut made = Copied {
        to: to.clone(),
        ..Copied::default()
    };
    made.record(top, to.clone());
    if top == Made::Folder
        && let Err(e) = copy_inside(
            from,
            &to,
            Links {
                from,
                to: &to,
                home,
            },
            &mut made,
        )
    {
        unmake(&made);
        return Err(e);
    }
    Ok(made)
}

fn unmake(made: &Copied) {
    for file in made.files.iter().chain(&made.links) {
        _ = fs::remove_file(file);
    }
    for folder in made.folders.iter().rev() {
        _ = fs::remove_dir(folder);
    }
}

fn copy_inside(dir: &Path, into: &Path, links: Links, made: &mut Copied) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let (src, dst) = (entry.path(), into.join(entry.file_name()));
        let kind = copy_entry(&src, &dst, entry.file_type()?, links)?;
        made.record(kind, dst.clone());
        if kind == Made::Folder {
            copy_inside(&src, &dst, links, made)?;
        }
    }
    Ok(())
}

fn copy_entry(src: &Path, dst: &Path, kind: FileType, links: Links) -> io::Result<Made> {
    if kind.is_dir() {
        fs::create_dir(dst)?;
        return Ok(Made::Folder);
    }
    if kind.is_symlink() {
        return copy_link(src, dst);
    }
    write_new(dst, &copied_bytes(src, links)?)?;
    Ok(Made::File)
}

#[cfg(unix)]
fn copy_link(src: &Path, dst: &Path) -> io::Result<Made> {
    std::os::unix::fs::symlink(fs::read_link(src)?, dst)?;
    Ok(Made::Link)
}

#[cfg(not(unix))]
fn copy_link(_: &Path, _: &Path) -> io::Result<Made> {
    Ok(Made::Skipped)
}

fn copied_bytes(src: &Path, links: Links) -> io::Result<Vec<u8>> {
    let bytes = fs::read(src)?;
    if src.extension().is_none_or(|e| e != "org") {
        return Ok(bytes);
    }
    let text = match String::from_utf8(bytes) {
        Ok(text) => new_ids(&text),
        Err(e) => return Ok(e.into_bytes()),
    };
    let edits = notebook::rewrite_links_edits(&text, src, links.from, links.to, links.home);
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
