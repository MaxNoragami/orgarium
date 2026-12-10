use super::ConfigFile;
use super::model::{Config, Folder, Look, Problem, Query, Sources, Tab};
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
    new_notebooks: Option<String>,
    inbox: Option<String>,
}

#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "a tab is a notebook (notebook, inbox, name, theme) or a view (in, filter, inbox, name, theme)"
)]
enum RawTab {
    Notebook(RawNotebook),
    View(RawView),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNotebook {
    notebook: String,
    inbox: Option<String>,
    name: Option<String>,
    theme: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawView {
    #[serde(rename = "in")]
    sources: Option<RawFolders>,
    filter: Option<String>,
    inbox: Option<String>,
    name: Option<String>,
    theme: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawFolders {
    One(String),
    Many(Vec<String>),
}

type Root = (PathBuf, PathBuf);

impl ConfigFile {
    pub(super) fn parse(&self, doc: &DocumentMut) -> io::Result<Loaded> {
        let top: Top = toml_edit::de::from_document(doc.clone()).map_err(|e| self.invalid(e))?;
        let path = |key: &str, written: Option<String>| match written {
            Some(w) if w.is_empty() => Err(self.invalid(format!("{key} is an empty path"))),
            w => Ok(w.map(|w| self.expand(&w))),
        };
        let new_notebooks = path("new_notebooks", top.new_notebooks)?;
        let inbox = path("inbox", top.inbox)?;
        let listed_notebooks = self.listed(doc);
        let entries = self.decode(doc)?;
        let (roots, mut out) = self.nesting(&entries);
        let inbox = inbox.map(|w| locate(&w, &roots).ok_or(w));
        if let Some(Err(outside)) = &inbox {
            out.push((usize::MAX, Problem::Inbox(outside.clone())));
        }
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
            new_notebooks,
            inbox: inbox.and_then(Result::ok),
            tabs,
            listed_notebooks,
            problems: out.into_iter().map(|(_, p)| p).collect(),
        };
        Ok(Loaded { config, at })
    }

    fn listed(&self, doc: &DocumentMut) -> Vec<PathBuf> {
        let Some(Item::ArrayOfTables(list)) = doc.get("tab") else {
            return Vec::new();
        };
        let written = list.iter().filter_map(|t| t.get("notebook")?.as_str());
        written
            .filter(|w| !w.is_empty())
            .map(|w| self.expand(w))
            .collect()
    }

    fn decode(&self, doc: &DocumentMut) -> io::Result<Vec<Result<RawTab, String>>> {
        let list = match doc.get("tab") {
            None => return Ok(Vec::new()),
            Some(Item::ArrayOfTables(list)) => list,
            Some(_) => return Err(self.invalid("tab: write each tab as a [[tab]] table")),
        };
        let decode = |t: &toml_edit::Table| {
            let value = Value::InlineTable(t.clone().into_inline_table());
            let raw = RawTab::deserialize(value.into_deserializer());
            raw.map_err(|e| e.message().to_owned())
                .and_then(no_empty_path)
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
        let resolve = |written: &String| {
            locate(&self.expand(written), roots)
                .ok_or_else(|| format!("{written:?} is not inside any notebook"))
        };
        let view = match raw {
            RawTab::Notebook(n) => {
                let root = self.expand(&n.notebook);
                let inbox = n.inbox.as_ref().map(resolve).transpose()?;
                if let (Some(written), Some(folder)) = (&n.inbox, &inbox)
                    && folder.notebook != root
                {
                    return Err(format!("inbox {written:?} is not inside this notebook"));
                }
                let look = Look {
                    name: n.name,
                    theme: n.theme,
                };
                return Ok(Tab::Notebook { root, inbox, look });
            }
            RawTab::View(view) => view,
        };
        let folders = view.sources.map(|f| match f {
            RawFolders::One(one) => vec![one],
            RawFolders::Many(many) => many,
        });
        let sources = match (folders, &view.filter) {
            (Some(list), _) if !list.is_empty() => {
                Sources::Folders(list.iter().map(resolve).collect::<Result<_, _>>()?)
            }
            (None, Some(_)) => Sources::All,
            _ => return Err("a view needs in or filter".into()),
        };
        let inbox = match (&view.inbox, &sources) {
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
        Ok(Tab::View { query, inbox, look })
    }
}

fn no_empty_path(raw: RawTab) -> Result<RawTab, String> {
    let empty = match &raw {
        RawTab::Notebook(n) if n.notebook.is_empty() => Some("notebook"),
        RawTab::Notebook(n) => n
            .inbox
            .as_ref()
            .is_some_and(String::is_empty)
            .then_some("inbox"),
        RawTab::View(v) => match &v.sources {
            Some(RawFolders::One(f)) if f.is_empty() => Some("in"),
            Some(RawFolders::Many(list)) if list.iter().any(String::is_empty) => Some("in"),
            _ => v
                .inbox
                .as_ref()
                .is_some_and(String::is_empty)
                .then_some("inbox"),
        },
    };
    match empty {
        Some(key) => Err(format!("{key} names an empty path")),
        None => Ok(raw),
    }
}

fn locate(folder: &Path, roots: &[Root]) -> Option<Folder> {
    let resolved = resolve_folder(folder);
    roots.iter().find_map(|(root, real)| {
        Some(Folder {
            notebook: root.clone(),
            dir: resolved.strip_prefix(real).ok()?.to_path_buf(),
        })
    })
}
