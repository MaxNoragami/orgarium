//! Notes in a folder tree: titles, Org IDs, and link resolution.
use folio_doc::{BlockKind, Document, DrawerBody};
use std::path::{Component, Path, PathBuf};

/// A link destination: a whole note or a heading with an ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub path: PathBuf,
    pub title: String,
    pub id: Option<String>,
    /// Block index of the heading, for heading-level IDs.
    pub block: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Index {
    pub root: PathBuf,
    pub notes: Vec<Note>,
}

/// Where a link leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Note { path: PathBuf, block: Option<usize> },
    External(String),
}

/// The notes folder for `file`: the nearest ancestor holding `.git` or
/// `.folio`, else the file's own folder.
pub fn root_for(file: &Path) -> PathBuf {
    let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
    dir.ancestors()
        .find(|d| d.join(".git").exists() || d.join(".folio").exists())
        .map(Path::to_path_buf)
        .unwrap_or(dir)
}

fn id_of(drawer: &BlockKind) -> Option<String> {
    let BlockKind::Drawer(d) = drawer else {
        return None;
    };
    let DrawerBody::Properties(props) = &d.body else {
        return None;
    };
    props
        .iter()
        .find(|p| p.key.eq_ignore_ascii_case("id"))
        .map(|p| p.value.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// Note title: `#+title`, else the first heading, else the file name.
pub fn title(doc: &Document, path: &Path) -> String {
    let keyword = doc.blocks.iter().find_map(|b| match &b.kind {
        BlockKind::Keyword(k) if k.key.eq_ignore_ascii_case("title") => {
            Some(k.value.trim().to_owned())
        }
        _ => None,
    });
    let heading = || {
        doc.blocks.iter().find_map(|b| match &b.kind {
            BlockKind::Heading(h) => Some(plain(&h.title)),
            _ => None,
        })
    };
    keyword
        .filter(|t| !t.is_empty())
        .or_else(heading)
        .unwrap_or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
}

fn plain(r: &folio_doc::Rich) -> String {
    r.text.replace(folio_doc::ATOM, "").trim().to_owned()
}

/// Destinations defined in one document.
pub fn notes_in(doc: &Document, path: &Path) -> Vec<Note> {
    let mut out = vec![Note {
        path: path.to_path_buf(),
        title: title(doc, path),
        id: None,
        block: None,
    }];
    let mut heading: Option<(usize, String)> = None;
    for (i, b) in doc.blocks.iter().enumerate() {
        match &b.kind {
            BlockKind::Heading(h) => heading = Some((i, plain(&h.title))),
            k @ BlockKind::Drawer(_) => {
                let Some(id) = id_of(k) else { continue };
                match &heading {
                    None => out[0].id = Some(id),
                    Some((block, title)) => out.push(Note {
                        path: path.to_path_buf(),
                        title: title.clone(),
                        id: Some(id),
                        block: Some(*block),
                    }),
                }
            }
            _ => {}
        }
    }
    out
}

impl Index {
    /// Read every `.org` file under `root`, skipping hidden folders.
    pub fn scan(root: &Path) -> Self {
        let mut notes = Vec::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for path in entries.flatten().map(|e| e.path()) {
                let hidden = path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'));
                if hidden {
                    continue;
                }
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "org")
                    && let Ok(src) = std::fs::read_to_string(&path)
                {
                    notes.extend(notes_in(&folio_org::parse(&src), &path));
                }
            }
        }
        notes.sort_by(|a, b| a.path.cmp(&b.path).then(a.block.cmp(&b.block)));
        Self {
            root: root.to_path_buf(),
            notes,
        }
    }

    /// Where `target` leads, relative to the note at `from`.
    pub fn resolve(&self, target: &str, from: &Path) -> Option<Destination> {
        if let Some(id) = target.strip_prefix("id:") {
            let id = id.split("::").next().unwrap_or(id);
            return self
                .notes
                .iter()
                .find(|n| n.id.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(id)))
                .map(|n| Destination::Note {
                    path: n.path.clone(),
                    block: n.block,
                });
        }
        let file = target.strip_prefix("file:").or_else(|| {
            let looks_local = target.ends_with(".org") && !target.contains("://");
            looks_local.then_some(target)
        });
        if let Some(file) = file {
            let file = file.split("::").next().unwrap_or(file);
            let base = from.parent().unwrap_or(Path::new("."));
            let path = normalize(&base.join(expand(file)));
            return path
                .exists()
                .then_some(Destination::Note { path, block: None });
        }
        target
            .contains(':')
            .then(|| Destination::External(target.to_owned()))
    }

    /// The link target to write for `note` from the note at `from`.
    pub fn target(note: &Note, from: &Path) -> String {
        match &note.id {
            Some(id) => format!("id:{id}"),
            None => {
                let base = from.parent().unwrap_or(Path::new("."));
                format!("file:{}", relative(&note.path, base).display())
            }
        }
    }
}

fn expand(file: &str) -> PathBuf {
    match (file.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => Path::new(&home).join(rest),
        _ => PathBuf::from(file),
    }
}

fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

/// `path` relative to the folder `base`.
fn relative(path: &Path, base: &Path) -> PathBuf {
    let (p, b): (Vec<_>, Vec<_>) = (path.components().collect(), base.components().collect());
    let common = p.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in common..b.len() {
        out.push("..");
    }
    for c in &p[common..] {
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_titles_ids_and_resolves_links() {
        let dir = std::env::temp_dir().join(format!("folio-notes-{}", std::process::id()));
        let sub = dir.join("zettel");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        let a = sub.join("a.org");
        let b = dir.join("b.org");
        std::fs::write(&a, ":PROPERTIES:\n:ID: AAA\n:END:\n#+title: Alpha\n* Part\n:PROPERTIES:\n:ID: PPP\n:END:\n").unwrap();
        std::fs::write(&b, "* Beta heading\n").unwrap();
        let index = Index::scan(&root_for(&a));
        let titles: Vec<_> = index
            .notes
            .iter()
            .map(|n| (n.title.as_str(), n.id.as_deref()))
            .collect();
        assert_eq!(
            titles,
            [
                ("Beta heading", None),
                ("Alpha", Some("AAA")),
                ("Part", Some("PPP"))
            ]
        );
        assert_eq!(
            index.resolve("id:PPP", &b),
            Some(Destination::Note {
                path: a.clone(),
                block: Some(2)
            })
        );
        assert_eq!(
            index.resolve("file:../b.org", &a),
            Some(Destination::Note {
                path: b.clone(),
                block: None
            })
        );
        assert_eq!(Index::target(&index.notes[0], &a), "file:../b.org");
        assert!(matches!(
            index.resolve("https://x.org", &a),
            Some(Destination::External(_))
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
