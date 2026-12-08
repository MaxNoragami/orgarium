use super::model::{Config, Look, Place, Problem, Sources, Tab, View};
use super::nest::{nested, resolve_folder};
use super::{ConfigFile, normalize};
use std::io;
use std::path::PathBuf;
use toml_edit::{DocumentMut, Item, Table, Value};

pub(super) struct Loaded {
    pub config: Config,
    /// Each tab's `[[tab]]` entry.
    pub at: Vec<usize>,
}

enum Entry {
    Notebook { root: PathBuf, look: Look },
    View(RawView),
    Bad(String),
}

struct RawView {
    sources: RawSources,
    folder: Option<String>,
    filter: Option<String>,
    place: Option<String>,
    look: Look,
}

enum RawSources {
    One(String),
    Many(Vec<String>),
    All,
}

/// A notebook tab's root, and that folder resolved.
type Root = (PathBuf, PathBuf);

impl ConfigFile {
    pub(super) fn parse(&self, doc: &DocumentMut) -> io::Result<Loaded> {
        let notebooks_folder = self.path_key(doc.get("notebooks"), "notebooks")?;
        let inbox = self.path_key(doc.get("inbox"), "inbox")?;
        let mut entries = Vec::new();
        for (i, t) in self.tables(doc, "tab")?.iter().enumerate() {
            entries.push(self.tab_entry(i + 1, t)?);
        }
        let mut loaded = self.resolve(entries);
        loaded.config.notebooks_folder = notebooks_folder;
        loaded.config.inbox = inbox;
        Ok(loaded)
    }

    fn tab_entry(&self, n: usize, t: &Table) -> io::Result<Entry> {
        let at = |key: &str| format!("tab {n}: {key}");
        let text = |key: &str| self.string(t.get(key), &at(key));
        let notebook = text("notebook")?;
        let sources = self.sources(t.get("in"), &at("in"))?;
        let look = Look {
            name: text("name")?,
            theme: text("theme")?,
        };
        Ok(match (notebook, sources) {
            (Some(_), Some(_)) => Entry::Bad("a tab is a notebook or a view, not both".into()),
            (None, None) => Entry::Bad("a tab needs notebook or in".into()),
            (Some(root), None) if root.is_empty() => {
                return Err(self.invalid(format!("{} is empty", at("notebook"))));
            }
            (Some(root), None) => Entry::Notebook {
                root: self.expand(&root),
                look,
            },
            (None, Some(sources)) => Entry::View(RawView {
                sources,
                folder: text("folder")?,
                filter: text("filter")?,
                place: text("place")?,
                look,
            }),
        })
    }

    fn resolve(&self, entries: Vec<Entry>) -> Loaded {
        let roots: Vec<Root> = entries
            .iter()
            .filter_map(|e| match e {
                Entry::Notebook { root, .. } => Some((root.clone(), resolve_folder(root))),
                _ => None,
            })
            .collect();
        let folders: Vec<_> = roots.iter().map(|r| r.0.clone()).collect();
        let mut problems: Vec<_> = nested(&folders).into_iter().map(Problem::Nested).collect();
        let (mut tabs, mut at) = (Vec::new(), Vec::new());
        for (i, entry) in entries.into_iter().enumerate() {
            let tab = match entry {
                Entry::Notebook { root, look } => Ok(Tab::Notebook { root, look }),
                Entry::View(raw) => self.view(&raw, &roots).map(Tab::View),
                Entry::Bad(why) => Err(why),
            };
            match tab {
                Ok(tab) => {
                    tabs.push(tab);
                    at.push(i);
                }
                Err(why) => problems.push(Problem::Tab { n: i + 1, why }),
            }
        }
        let config = Config {
            tabs,
            problems,
            ..Config::default()
        };
        Loaded { config, at }
    }

    fn view(&self, raw: &RawView, roots: &[Root]) -> Result<View, String> {
        let find = |written: &String| {
            let resolved = resolve_folder(&self.expand(written));
            let root = roots.iter().find(|r| r.1 == resolved);
            root.cloned()
                .ok_or_else(|| format!("in names {written:?}, which has no notebook tab"))
        };
        let (reads, relative) = match &raw.sources {
            RawSources::All => (roots.to_vec(), false),
            RawSources::One(written) => (vec![find(written)?], true),
            RawSources::Many(written) => {
                (written.iter().map(find).collect::<Result<_, _>>()?, false)
            }
        };
        let place = |key: &str, written: &Option<String>| {
            let place = written
                .as_ref()
                .map(|w| self.place(key, w, &reads, relative));
            place.transpose()
        };
        let folder = place("folder", &raw.folder)?;
        if folder.is_none() && raw.filter.is_none() {
            return Err("a view needs a folder or a filter".into());
        }
        let sources = match raw.sources {
            RawSources::All => Sources::All,
            _ => Sources::Notebooks(reads.iter().map(|r| r.0.clone()).collect()),
        };
        Ok(View {
            sources,
            place: place("place", &raw.place)?.or_else(|| folder.clone()),
            folder,
            filter: raw.filter.clone(),
            look: raw.look.clone(),
        })
    }

    fn place(
        &self,
        key: &str,
        written: &str,
        reads: &[Root],
        relative: bool,
    ) -> Result<Place, String> {
        let full = match reads {
            [(root, _)] if relative => normalize(&root.join(written)),
            _ => self.expand(written),
        };
        let resolved = resolve_folder(&full);
        reads
            .iter()
            .find_map(|(root, real)| {
                let dir = resolved.strip_prefix(real).ok()?;
                Some(Place {
                    notebook: root.clone(),
                    dir: dir.to_path_buf(),
                })
            })
            .ok_or_else(|| format!("{key} {written:?} is not in a notebook the view reads from"))
    }

    fn tables<'d>(&self, doc: &'d DocumentMut, key: &str) -> io::Result<Vec<&'d Table>> {
        match doc.get(key) {
            None => Ok(Vec::new()),
            Some(Item::ArrayOfTables(list)) => Ok(list.iter().collect()),
            Some(_) => Err(self.invalid(format!("{key}: write each {key} as a [[{key}]] table"))),
        }
    }

    fn sources(&self, item: Option<&Item>, at: &str) -> io::Result<Option<RawSources>> {
        let not = || self.invalid(format!("{at} is not a string or a list of them"));
        let empty = || self.invalid(format!("{at} is empty"));
        let Some(item) = item else { return Ok(None) };
        Ok(Some(match item.as_value().ok_or_else(not)? {
            Value::String(s) if s.value() == "*" => RawSources::All,
            Value::String(s) if s.value().is_empty() => return Err(empty()),
            Value::String(s) => RawSources::One(s.value().clone()),
            Value::Array(list) if list.is_empty() => return Err(empty()),
            Value::Array(list) => RawSources::Many(
                list.iter()
                    .map(|v| v.as_str().map(str::to_owned).ok_or_else(not))
                    .collect::<io::Result<_>>()?,
            ),
            _ => return Err(not()),
        }))
    }

    fn path_key(&self, item: Option<&Item>, at: &str) -> io::Result<Option<PathBuf>> {
        match self.string(item, at)? {
            Some(path) if path.is_empty() => Err(self.invalid(format!("{at} is empty"))),
            path => Ok(path.map(|p| self.expand(&p))),
        }
    }

    fn string(&self, item: Option<&Item>, at: &str) -> io::Result<Option<String>> {
        match item.map(Item::as_str) {
            None => Ok(None),
            Some(Some(text)) => Ok(Some(text.to_owned())),
            Some(None) => Err(self.invalid(format!("{at} is not a string"))),
        }
    }
}
