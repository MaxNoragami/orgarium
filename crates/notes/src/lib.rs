//! Notes in a folder tree: titles, Org IDs, and link resolution.
mod snapshot;
use org_model::{BlockKind, Document, DrawerBody};
pub use snapshot::{IndexSnapshot, IndexState, LinkTarget, parse_link, walk_org_files};
use std::path::{Component, Path, PathBuf};

/// A link destination: a whole note or a heading with an ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub path: PathBuf,
    pub title: String,
    pub id: Option<String>,
    /// Whether the destination is a heading rather than the whole note.
    pub heading: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Index {
    pub root: PathBuf,
    pub notes: Vec<Note>,
}

/// Where a link leads: a note, with the ID to find in it once it is read again, or anything else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Note { path: PathBuf, id: Option<String> },
    External(String),
}

/// Where an ID is defined in a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The note itself, in a drawer before its first heading.
    Note,
    /// The heading at this block.
    Heading(usize),
}

/// The notes folder for `file`: the nearest ancestor holding `.git` or
/// `.orgarium`, else the file's own folder.
pub fn root_for(file: &Path) -> PathBuf {
    let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
    dir.ancestors()
        .find(|d| d.join(".git").exists() || d.join(".orgarium").exists())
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

/// Note title: the values of its `#+title:` lines joined with a space, as Org joins them, else the first heading, else the file name.
pub fn title(doc: &Document, path: &Path) -> String {
    let titles: Vec<String> = (doc.blocks.iter())
        .filter_map(|b| match &b.kind {
            BlockKind::Title(t) => Some(plain(&t.text)),
            _ => None,
        })
        .filter(|t| !t.is_empty())
        .collect();
    let keyword = Some(titles.join(" "));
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

fn plain(r: &org_model::Rich) -> String {
    r.text.replace(org_model::ATOM, "").trim().to_owned()
}

/// Destinations defined in one document.
pub fn notes_in(doc: &Document, path: &Path) -> Vec<Note> {
    let mut out = vec![Note {
        path: path.to_path_buf(),
        title: title(doc, path),
        id: None,
        heading: false,
    }];
    for (place, id) in ids(doc) {
        match place {
            Place::Note => out[0].id = Some(id),
            Place::Heading(i) => out.push(Note {
                path: path.to_path_buf(),
                title: heading_title(doc, i),
                id: Some(id),
                heading: true,
            }),
        }
    }
    out
}

/// Where `id` is defined in `doc`, matched as Org matches IDs, without case.
pub fn locate(doc: &Document, id: &str) -> Option<Place> {
    ids(doc)
        .into_iter()
        .find_map(|(place, x)| x.eq_ignore_ascii_case(id).then_some(place))
}

/// Each `:ID:` property in `doc` with the note or heading it belongs to.
fn ids(doc: &Document) -> Vec<(Place, String)> {
    let mut place = Place::Note;
    let mut out = Vec::new();
    for (i, b) in doc.blocks.iter().enumerate() {
        match &b.kind {
            BlockKind::Heading(_) => place = Place::Heading(i),
            k @ BlockKind::Drawer(_) => out.extend(id_of(k).map(|id| (place, id))),
            _ => {}
        }
    }
    out
}

fn heading_title(doc: &Document, i: usize) -> String {
    match &doc.blocks[i].kind {
        BlockKind::Heading(h) => plain(&h.title),
        _ => String::new(),
    }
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
                    notes.extend(notes_in(&org_syntax::parse(&src), &path));
                }
            }
        }
        notes.sort_by(|a, b| a.path.cmp(&b.path));
        Self {
            root: root.to_path_buf(),
            notes,
        }
    }

    /// Replace the destinations of the note at `path` with those `doc` defines.
    pub fn update(&mut self, path: &Path, doc: &Document) {
        self.notes.retain(|n| n.path != path);
        let at = self.notes.partition_point(|n| n.path.as_path() < path);
        self.notes.splice(at..at, notes_in(doc, path));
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
                    id: Some(id.to_owned()),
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
                .then_some(Destination::Note { path, id: None });
        }
        target
            .contains(':')
            .then(|| Destination::External(target.to_owned()))
    }

    /// The title of the note `target` leads to from the note at `from`, found by [`Self::resolve`], as following the link finds it: the heading with its ID, or the whole note.
    pub fn title_of(&self, target: &str, from: &Path) -> Option<String> {
        let Destination::Note { path, id } = self.resolve(target, from)? else {
            return None;
        };
        let here = self.notes.iter().filter(|n| n.path == path);
        let mut here = here.collect::<Vec<_>>().into_iter();
        let by_id = |n: &&Note| {
            (id.as_deref())
                .is_some_and(|id| n.id.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(id)))
        };
        let note = here
            .clone()
            .find(by_id)
            .or_else(|| here.find(|n| !n.heading))?;
        Some(note.title.clone())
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
    fn a_title_on_several_lines_is_their_values_joined_with_a_space() {
        let doc = org_syntax::parse("#+title: A\n#+author: x\n#+title: B\n* H\n#+title: C\n");
        assert_eq!(title(&doc, Path::new("n.org")), "A B C");
    }

    #[test]
    fn indexes_titles_ids_and_resolves_links() {
        let dir = std::env::temp_dir().join(format!("notes-{}", std::process::id()));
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
                id: Some("PPP".into())
            })
        );
        let doc = org_syntax::parse(&std::fs::read_to_string(&a).unwrap());
        assert_eq!(locate(&doc, "ppp"), Some(Place::Heading(2)));
        assert_eq!(locate(&doc, "AAA"), Some(Place::Note));
        assert_eq!(locate(&doc, "BBB"), None);
        assert_eq!(
            index.resolve("file:../b.org", &a),
            Some(Destination::Note {
                path: b.clone(),
                id: None
            })
        );
        assert_eq!(Index::target(&index.notes[0], &a), "file:../b.org");
        assert!(matches!(
            index.resolve("https://x.org", &a),
            Some(Destination::External(_))
        ));
        for (target, from, title) in [
            ("id:aaa", &a, Some("Alpha")),
            ("id:AAA", &a, Some("Alpha")),
            ("id:ppp", &b, Some("Part")),
            ("file:a.org", &a, Some("Alpha")),
            ("file:../b.org", &a, Some("Beta heading")),
            ("id:none", &a, None),
            ("https://x.org", &a, None),
        ] {
            assert_eq!(index.title_of(target, from).as_deref(), title, "{target}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
