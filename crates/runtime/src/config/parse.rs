use super::ConfigFile;
use super::model::{Config, Look, Place, Problem, Query, Sources, Tab};
use super::nest::{left_out, resolve_folder};
use std::io;
use std::path::{Path, PathBuf};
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
    sources: Option<Vec<String>>,
    filter: Option<String>,
    place: Option<String>,
    look: Look,
}

/// A notebook tab's root, and that folder resolved.
type Root = (PathBuf, PathBuf);

impl ConfigFile {
    pub(super) fn parse(&self, doc: &DocumentMut) -> io::Result<Loaded> {
        let notebooks_folder = self.path_key(doc.get("notebooks"), "notebooks")?;
        let inbox = self.path_key(doc.get("inbox"), "inbox")?;
        let mut entries = Vec::new();
        for (i, t) in self.tables(doc)?.iter().enumerate() {
            entries.push(self.entry(i + 1, t)?);
        }
        let mut loaded = self.resolve(entries);
        loaded.config.notebooks_folder = notebooks_folder;
        loaded.config.inbox = inbox;
        Ok(loaded)
    }

    fn entry(&self, n: usize, t: &Table) -> io::Result<Entry> {
        let at = |key: &str| format!("tab {n}: {key}");
        let text = |key: &str| self.string(t.get(key), &at(key));
        let notebook = text("notebook")?;
        let sources = self.sources(t.get("in"), &at("in"))?;
        let (filter, place) = (text("filter")?, text("place")?);
        let look = Look {
            name: text("name")?,
            theme: text("theme")?,
        };
        Ok(match notebook {
            Some(root) if root.is_empty() => {
                return Err(self.invalid(format!("{} is empty", at("notebook"))));
            }
            Some(_) if sources.is_some() || filter.is_some() || place.is_some() => {
                Entry::Bad("a tab is a notebook or a view, not both".into())
            }
            Some(root) => Entry::Notebook {
                root: self.expand(&root),
                look,
            },
            None if sources.is_none() && filter.is_none() => {
                Entry::Bad("a tab needs notebook, in, or filter".into())
            }
            None => Entry::View(RawView {
                sources,
                filter,
                place,
                look,
            }),
        })
    }

    fn resolve(&self, entries: Vec<Entry>) -> Loaded {
        let notebooks: Vec<_> = (entries.iter().enumerate())
            .filter_map(|(i, e)| match e {
                Entry::Notebook { root, .. } => Some((i, root.clone())),
                _ => None,
            })
            .collect();
        let folders: Vec<_> = notebooks.iter().map(|n| n.1.clone()).collect();
        let mut out: Vec<_> = left_out(&folders)
            .into_iter()
            .map(|(k, pair)| (notebooks[k].0, Problem::Nested(pair)))
            .collect();
        let roots: Vec<Root> = notebooks
            .iter()
            .filter(|(i, _)| !out.iter().any(|(j, _)| i == j))
            .map(|(_, root)| (root.clone(), resolve_folder(root)))
            .collect();
        let (mut tabs, mut at) = (Vec::new(), Vec::new());
        for (i, entry) in entries.into_iter().enumerate() {
            let tab = match entry {
                _ if out.iter().any(|(j, _)| *j == i) => continue,
                Entry::Notebook { root, look } => Ok(Tab::Notebook { root, look }),
                Entry::View(raw) => self.view(raw, &roots),
                Entry::Bad(why) => Err(why),
            };
            match tab {
                Ok(tab) => {
                    tabs.push(tab);
                    at.push(i);
                }
                Err(why) => out.push((i, Problem::Tab { n: i + 1, why })),
            }
        }
        out.sort_by_key(|(i, _)| *i);
        let problems = out.into_iter().map(|(_, p)| p).collect();
        let config = Config {
            tabs,
            problems,
            ..Config::default()
        };
        Loaded { config, at }
    }

    fn view(&self, raw: RawView, roots: &[Root]) -> Result<Tab, String> {
        let mut folders = Vec::new();
        let mut reads = Vec::new();
        for written in raw.sources.iter().flatten() {
            let folder = self.expand(written);
            let place = locate(&folder, roots)
                .ok_or_else(|| format!("in names {written:?}, which is in no notebook tab"))?;
            folders.push(folder);
            reads.push(place.notebook);
        }
        let folder_view = folders.len() == 1 && raw.filter.is_none();
        let place = match &raw.place {
            Some(_) if folder_view => return Err("a folder view's place is its folder".into()),
            Some(written) => {
                let place = locate(&self.expand(written), roots);
                let readable = |p: &Place| raw.sources.is_none() || reads.contains(&p.notebook);
                let place = place.filter(readable).ok_or_else(|| {
                    format!("place {written:?} is not in a notebook the view reads from")
                })?;
                Some(place)
            }
            None if folder_view => locate(&folders[0], roots),
            None => None,
        };
        let sources = match raw.sources {
            None => Sources::All,
            Some(_) => Sources::Folders(folders),
        };
        Ok(Tab::View {
            query: Query {
                sources,
                filter: raw.filter,
            },
            place,
            look: raw.look,
        })
    }

    fn tables<'d>(&self, doc: &'d DocumentMut) -> io::Result<Vec<&'d Table>> {
        match doc.get("tab") {
            None => Ok(Vec::new()),
            Some(Item::ArrayOfTables(list)) => Ok(list.iter().collect()),
            Some(_) => Err(self.invalid("tab: write each tab as a [[tab]] table")),
        }
    }

    fn sources(&self, item: Option<&Item>, at: &str) -> io::Result<Option<Vec<String>>> {
        let not = || self.invalid(format!("{at} is not a string or a list of them"));
        let Some(item) = item else { return Ok(None) };
        let list = match item.as_value().ok_or_else(not)? {
            Value::String(s) => vec![s.value().clone()],
            Value::Array(list) => (list.iter())
                .map(|v| v.as_str().map(str::to_owned).ok_or_else(not))
                .collect::<io::Result<_>>()?,
            _ => return Err(not()),
        };
        if list.is_empty() || list.iter().any(String::is_empty) {
            return Err(self.invalid(format!("{at} is empty")));
        }
        Ok(Some(list))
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

fn locate(folder: &Path, roots: &[Root]) -> Option<Place> {
    let resolved = resolve_folder(folder);
    roots.iter().find_map(|(root, real)| {
        Some(Place {
            notebook: root.clone(),
            dir: resolved.strip_prefix(real).ok()?.to_path_buf(),
        })
    })
}
