use super::model::{Config, Look, Place, Problem, Query, Removal, Sources, Tab, inside};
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

    pub fn add_view(&self, query: &Query, place: Option<&Place>, look: &Look) -> io::Result<()> {
        let mut doc = self.read()?;
        self.parse(&doc)?;
        let entry = self.view_entry(query, place, look)?;
        let list = tabs(&mut doc);
        list.push(entry);
        let n = list.len();
        let problem = (self.parse(&doc)?.config.problems.into_iter())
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
        let mut changed = Vec::new();
        let mut removal = Removal {
            tab,
            views_gone: Vec::new(),
            views_changed: Vec::new(),
            inbox_moves: false,
        };
        if let Tab::Notebook { root, .. } = &removal.tab {
            for (k, view) in config.tabs.iter().enumerate() {
                if !matches!(view, Tab::View { .. }) {
                    continue;
                }
                let entry = loaded.at[k];
                let table = tabs(&mut doc).get_mut(entry).expect("parsed");
                match self.narrow(table, root) {
                    None => {
                        gone.push(entry);
                        removal.views_gone.push(view.clone());
                    }
                    Some(true) => changed.push((k, entry)),
                    Some(false) => {}
                }
            }
            removal.inbox_moves = move_inbox(&mut doc, config, root);
        }
        gone.sort_unstable();
        let list = tabs(&mut doc);
        for entry in gone.iter().rev() {
            list.remove(*entry);
        }
        let after = self.parse(&doc)?;
        for (k, entry) in changed {
            let entry = entry - gone.iter().filter(|g| **g < entry).count();
            let now = after
                .at
                .iter()
                .position(|e| *e == entry)
                .expect("still valid");
            let pair = (config.tabs[k].clone(), after.config.tabs[now].clone());
            removal.views_changed.push(pair);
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

    /// True if the file changed.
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

    fn view_entry(&self, query: &Query, place: Option<&Place>, look: &Look) -> io::Result<Table> {
        let mut t = Table::new();
        match &query.sources {
            Sources::All => {}
            Sources::Folders(folders) if folders.is_empty() => {
                return Err(refused("a view reads from one folder or more"));
            }
            Sources::Folders(folders) if folders.len() == 1 => {
                t.insert("in", value(self.shown(&folders[0])?));
            }
            Sources::Folders(folders) => {
                let shown = folders.iter().map(|f| self.shown(f));
                t.insert("in", value(shown.collect::<io::Result<Array>>()?));
            }
        }
        if let Some(filter) = &query.filter {
            t.insert("filter", value(filter));
        }
        let folder_view =
            matches!(&query.sources, Sources::Folders(f) if f.len() == 1) && query.filter.is_none();
        if let Some(place) = place.filter(|_| !folder_view) {
            t.insert("place", value(self.shown(&place.path())?));
        }
        for (key, text) in [("name", &look.name), ("theme", &look.theme)] {
            if let Some(text) = text {
                t.insert(key, value(text));
            }
        }
        Ok(t)
    }

    /// None when nothing the view reads is left; else whether it changed.
    fn narrow(&self, table: &mut Table, root: &Path) -> Option<bool> {
        let gone = |s: &str| inside(&self.expand(s), root);
        let mut changed = false;
        match table.get_mut("in") {
            Some(Item::Value(Value::String(s))) if gone(s.value()) => return None,
            Some(Item::Value(Value::Array(list))) => {
                let before = list.len();
                list.retain(|v| !v.as_str().is_some_and(gone));
                if list.is_empty() {
                    return None;
                }
                changed = list.len() != before;
            }
            _ => {}
        }
        if table.get("place").and_then(Item::as_str).is_some_and(gone) {
            table.remove("place");
            changed = true;
        }
        let one = match table.get("in") {
            Some(Item::Value(Value::Array(list))) => list.len() == 1,
            in_ => in_.is_some(),
        };
        // Left with one folder and no filter, it is a folder view, whose place is its folder.
        if changed && one && !table.contains_key("filter") {
            table.remove("place");
        }
        Some(changed)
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
        Some(inbox) => inside(inbox, root),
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

fn refused(msg: impl ToString) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, msg.to_string())
}

fn no_tab(index: usize) -> io::Error {
    refused(format!("there is no tab {index}"))
}
