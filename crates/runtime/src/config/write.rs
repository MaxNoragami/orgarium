use super::model::{Config, Place, Problem, Removal, Sources, Tab, View};
use super::nest::{nested, resolve_folder};
use super::{ConfigFile, normalize};
use std::io::{self, ErrorKind};
use std::path::Path;
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, Value, value};

impl ConfigFile {
    /// True if the file changed.
    pub fn add_notebook(&self, folder: &Path) -> io::Result<bool> {
        let mut doc = self.read()?;
        let folder = normalize(folder);
        let mut paths: Vec<_> = self
            .parse(&doc)?
            .config
            .notebooks()
            .into_iter()
            .map(|n| resolve_folder(&n.path))
            .collect();
        let resolved = resolve_folder(&folder);
        if paths.contains(&resolved) {
            return Ok(false);
        }
        paths.push(resolved.clone());
        let pairs = nested(&paths);
        if let Some(pair) = pairs
            .iter()
            .find(|p| p.inner == resolved || p.outer == resolved)
        {
            let msg = if pair.inner == resolved {
                format!(
                    "{} is inside the notebook {}",
                    folder.display(),
                    pair.outer.display()
                )
            } else {
                format!(
                    "{} holds the notebook {}",
                    folder.display(),
                    pair.inner.display()
                )
            };
            return Err(refused(format!("{msg}, and notebooks do not nest")));
        }
        let mut entry = Table::new();
        entry.insert("notebook", value(self.shown(&folder)?));
        tabs(&mut doc).push(entry);
        self.write(&doc).map(|()| true)
    }

    pub fn add_view(&self, view: &View) -> io::Result<()> {
        let mut doc = self.read()?;
        self.parse(&doc)?;
        let entry = self.view_entry(view)?;
        let list = tabs(&mut doc);
        list.push(entry);
        let n = list.len();
        let problem = self
            .parse(&doc)?
            .config
            .problems
            .into_iter()
            .find(|p| matches!(p, Problem::Tab { n: m, .. } if *m == n));
        match problem {
            Some(problem) => Err(refused(problem)),
            None => self.write(&doc),
        }
    }

    /// A notebook tab takes with it what the views read from it.
    pub fn remove_tab(&self, index: usize) -> io::Result<Removal> {
        let mut doc = self.read()?;
        let loaded = self.parse(&doc)?;
        let config = &loaded.config;
        let tab = config
            .tabs
            .get(index)
            .cloned()
            .ok_or_else(|| no_tab(index))?;
        let mut gone = vec![loaded.at[index]];
        let mut removal = Removal {
            tab,
            views_gone: Vec::new(),
            views_changed: Vec::new(),
            inbox_moves: false,
        };
        if let Tab::Notebook { root, .. } = &removal.tab {
            for (k, after) in config.cascade(root) {
                let Tab::View(before) = &config.tabs[k] else {
                    unreachable!("cascade lists views")
                };
                let entry = loaded.at[k];
                match after {
                    None => {
                        gone.push(entry);
                        removal.views_gone.push(before.clone());
                    }
                    Some(after) => {
                        let table = tabs(&mut doc).get_mut(entry).expect("parsed");
                        self.narrow(table, root, before);
                        removal.views_changed.push((before.clone(), after));
                    }
                }
            }
            removal.inbox_moves = move_inbox(&mut doc, config, root);
        }
        gone.sort_unstable();
        let list = tabs(&mut doc);
        for entry in gone.into_iter().rev() {
            list.remove(entry);
        }
        self.write(&doc)?;
        Ok(removal)
    }

    pub fn remove_notebook(&self, folder: &Path) -> io::Result<Option<Removal>> {
        let folder = resolve_folder(&normalize(folder));
        let config = self.load()?;
        let index = config.tabs.iter().position(
            |t| matches!(t, Tab::Notebook { root, .. } if resolve_folder(root) == folder),
        );
        index.map(|i| self.remove_tab(i)).transpose()
    }

    /// True if the file changed.
    pub fn move_tab(&self, from: usize, to: usize) -> io::Result<bool> {
        let mut doc = self.read()?;
        let at = self.parse(&doc)?.at;
        if let Some(i) = [from, to].into_iter().find(|i| *i >= at.len()) {
            return Err(no_tab(i));
        }
        if from == to {
            return Ok(false);
        }
        let moved = at[from];
        let shift = |e: usize| if e > moved { e - 1 } else { e };
        let mut others = at.clone();
        others.remove(from);
        let dest = match others.get(to) {
            Some(e) => shift(*e),
            None => shift(*others.last().expect("two tabs at least")) + 1,
        };
        let list = tabs(&mut doc);
        let entry = list.remove(moved);
        list.insert(dest, entry);
        order(list);
        self.write(&doc).map(|()| true)
    }

    /// Name the notebook tab for `folder`, or take its name away with none. True if the file changed.
    pub fn set_name(&self, folder: &Path, name: Option<&str>) -> io::Result<bool> {
        let mut doc = self.read()?;
        let loaded = self.parse(&doc)?;
        let folder = normalize(folder);
        let index = loaded
            .config
            .tabs
            .iter()
            .position(|t| matches!(t, Tab::Notebook { root, .. } if *root == folder));
        let Some(index) = index else {
            return Ok(false);
        };
        let table = tabs(&mut doc).get_mut(loaded.at[index]).expect("parsed");
        if table.get("name").and_then(Item::as_str) == name {
            return Ok(false);
        }
        match name {
            Some(name) => _ = table.insert("name", value(name)),
            None => _ = table.remove("name"),
        }
        self.write(&doc).map(|()| true)
    }

    fn view_entry(&self, view: &View) -> io::Result<Table> {
        let mut t = Table::new();
        let one = match &view.sources {
            Sources::All => {
                t.insert("in", value("*"));
                false
            }
            Sources::Notebooks(roots) if roots.is_empty() => {
                return Err(refused("a view reads from one notebook or more"));
            }
            Sources::Notebooks(roots) if roots.len() == 1 => {
                t.insert("in", value(self.shown(&roots[0])?));
                true
            }
            Sources::Notebooks(roots) => {
                let shown = roots.iter().map(|r| self.shown(r));
                t.insert("in", value(shown.collect::<io::Result<Array>>()?));
                false
            }
        };
        let written = |p: &Place| match one {
            true => relative(&p.dir),
            false => self.shown(&p.notebook.join(&p.dir)),
        };
        if let Some(folder) = &view.folder {
            t.insert("folder", value(written(folder)?));
        }
        if let Some(filter) = &view.filter {
            t.insert("filter", value(filter));
        }
        if let Some(place) = view
            .place
            .as_ref()
            .filter(|p| Some(*p) != view.folder.as_ref())
        {
            t.insert("place", value(written(place)?));
        }
        for (key, text) in [("name", &view.look.name), ("theme", &view.look.theme)] {
            if let Some(text) = text {
                t.insert(key, value(text));
            }
        }
        Ok(t)
    }

    fn narrow(&self, table: &mut Table, root: &Path, before: &View) {
        let real = resolve_folder(root);
        if let Some(Item::Value(Value::Array(list))) = table.get_mut("in") {
            list.retain(|v| {
                v.as_str()
                    .is_none_or(|s| resolve_folder(&self.expand(s)) != real)
            });
            list.fmt();
        }
        for (key, place) in [("folder", &before.folder), ("place", &before.place)] {
            if place.as_ref().is_some_and(|p| p.notebook == root) {
                table.remove(key);
            }
        }
    }
}

/// The file writes tables in the order of their positions, so the tabs take their slots in their own order.
fn order(list: &mut ArrayOfTables) {
    let mut slots: Vec<_> = list.iter().filter_map(Table::position).collect();
    slots.sort_unstable();
    let Some(last) = slots.last().copied() else {
        return;
    };
    for (i, t) in list.iter_mut().enumerate() {
        t.set_position(Some(slots.get(i).copied().unwrap_or(last)));
    }
}

fn move_inbox(doc: &mut DocumentMut, config: &Config, root: &Path) -> bool {
    let first = config.notebooks().into_iter().next().map(|n| n.path);
    let moves = match &config.inbox {
        Some(inbox) => resolve_folder(inbox).starts_with(resolve_folder(root)),
        None => first.as_deref() == Some(root),
    };
    if moves && config.inbox.is_some() {
        doc.remove("inbox");
    }
    moves
}

fn tabs(doc: &mut DocumentMut) -> &mut ArrayOfTables {
    doc.entry("tab")
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .expect("checked by parse")
}

fn relative(dir: &Path) -> io::Result<String> {
    let parts: Option<Vec<_>> = dir.components().map(|c| c.as_os_str().to_str()).collect();
    parts.map(|p| p.join("/")).ok_or_else(|| {
        refused(format!(
            "{}: a TOML file can only name a folder in UTF-8",
            dir.display()
        ))
    })
}

fn refused(msg: impl ToString) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, msg.to_string())
}

fn no_tab(index: usize) -> io::Error {
    refused(format!("there is no tab {index}"))
}
