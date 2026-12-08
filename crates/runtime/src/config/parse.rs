use super::ConfigFile;
use super::model::{Config, Look, Place, Problem, Query, Sources, Tab};
use super::nest::{left_out, resolve_folder};
use serde::Deserialize;
use serde::de::IntoDeserializer;
use std::io;
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Value};

pub(super) struct Loaded {
    pub config: Config,
    pub at: Vec<usize>,
}

#[derive(Deserialize)]
struct Top {
    notebooks: Option<String>,
    inbox: Option<String>,
}

#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "a tab is a notebook (notebook, name, theme) or a view (in, filter, place, name, theme)"
)]
enum RawTab {
    Notebook(RawNotebook),
    View(RawView),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNotebook {
    notebook: String,
    name: Option<String>,
    theme: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawView {
    #[serde(rename = "in")]
    sources: Option<Folders>,
    filter: Option<String>,
    place: Option<String>,
    name: Option<String>,
    theme: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Folders {
    One(String),
    Many(Vec<String>),
}

/// A notebook tab's root, and that folder resolved.
type Root = (PathBuf, PathBuf);

impl ConfigFile {
    pub(super) fn parse(&self, doc: &DocumentMut) -> io::Result<Loaded> {
        let top: Top = toml_edit::de::from_document(doc.clone()).map_err(|e| self.invalid(e))?;
        let entries = self.decode(doc)?;
        let (roots, mut out) = self.nesting(&entries);
        let (mut tabs, mut at) = (Vec::new(), Vec::new());
        for (i, entry) in entries.into_iter().enumerate() {
            if out.iter().any(|(j, _)| *j == i) {
                continue;
            }
            match entry.and_then(|raw| self.resolve(raw, &roots)) {
                Ok(tab) => {
                    tabs.push(tab);
                    at.push(i);
                }
                Err(why) => out.push((i, Problem::Tab { n: i + 1, why })),
            }
        }
        out.sort_by_key(|(i, _)| *i);
        let config = Config {
            notebooks_folder: top.notebooks.map(|p| self.expand(&p)),
            inbox: top.inbox.map(|p| self.expand(&p)),
            tabs,
            problems: out.into_iter().map(|(_, p)| p).collect(),
        };
        Ok(Loaded { config, at })
    }

    fn decode(&self, doc: &DocumentMut) -> io::Result<Vec<Result<RawTab, String>>> {
        let list = match doc.get("tab") {
            None => return Ok(Vec::new()),
            Some(Item::ArrayOfTables(list)) => list,
            Some(_) => return Err(self.invalid("tab: write each tab as a [[tab]] table")),
        };
        let decode = |t: &toml_edit::Table| {
            let value = Value::InlineTable(t.clone().into_inline_table());
            RawTab::deserialize(value.into_deserializer()).map_err(|e| e.message().to_owned())
        };
        Ok(list.iter().map(decode).collect())
    }

    fn nesting(&self, entries: &[Result<RawTab, String>]) -> (Vec<Root>, Vec<(usize, Problem)>) {
        let notebooks: Vec<_> = (entries.iter().enumerate())
            .filter_map(|(i, e)| match e {
                Ok(RawTab::Notebook(n)) => Some((i, self.expand(&n.notebook))),
                _ => None,
            })
            .collect();
        let folders: Vec<_> = notebooks.iter().map(|n| n.1.clone()).collect();
        let out: Vec<_> = left_out(&folders)
            .into_iter()
            .map(|(k, pair)| (notebooks[k].0, Problem::Nested(pair)))
            .collect();
        let roots = (notebooks.into_iter())
            .filter(|(i, _)| !out.iter().any(|(j, _)| j == i))
            .map(|(_, root)| {
                let real = resolve_folder(&root);
                (root, real)
            })
            .collect();
        (roots, out)
    }

    fn resolve(&self, raw: RawTab, roots: &[Root]) -> Result<Tab, String> {
        let view = match raw {
            RawTab::Notebook(n) => {
                let look = Look {
                    name: n.name,
                    theme: n.theme,
                };
                let root = self.expand(&n.notebook);
                return Ok(Tab::Notebook { root, look });
            }
            RawTab::View(view) => view,
        };
        let resolve = |written: &String| {
            locate(&self.expand(written), roots)
                .ok_or_else(|| format!("{written:?} is not inside any notebook"))
        };
        let folders = view.sources.map(|f| match f {
            Folders::One(one) => vec![one],
            Folders::Many(many) => many,
        });
        let sources = match (folders, &view.filter) {
            (Some(list), _) if !list.is_empty() => {
                Sources::Folders(list.iter().map(resolve).collect::<Result<_, _>>()?)
            }
            (None, Some(_)) => Sources::All,
            _ => return Err("a view needs in or filter".into()),
        };
        let place = match (&view.place, &sources) {
            (Some(written), _) => Some(resolve(written)?),
            (None, Sources::Folders(one)) if one.len() == 1 && view.filter.is_none() => {
                Some(one[0].clone())
            }
            _ => None,
        };
        let query = Query {
            sources,
            filter: view.filter,
        };
        let look = Look {
            name: view.name,
            theme: view.theme,
        };
        Ok(Tab::View { query, place, look })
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
