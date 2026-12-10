use super::notebook_tree::Key;
use gpui::{App, Global};
use runtime::spine::Key as Tab;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct UiState {
    pub pinned: bool,
    pub width: f32,
    pub float_width: f32,
    pub(super) sorts: BTreeMap<(String, bool), (Key, bool)>,
}

impl Default for UiState {
    fn default() -> Self {
        UiState {
            pinned: false,
            width: 260.,
            float_width: 280.,
            sorts: BTreeMap::new(),
        }
    }
}

#[derive(Default)]
struct Kept {
    state: UiState,
    file: Option<PathBuf>,
}
impl Global for Kept {}

pub fn parse(text: &str) -> UiState {
    let mut state = UiState::default();
    for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
        match (key.trim(), value.trim()) {
            ("drawer", "pinned") => state.pinned = true,
            ("drawer", "floating") => state.pinned = false,
            ("drawer-width", w) => state.width = w.parse().unwrap_or(state.width),
            ("drawer-float-width", w) => state.float_width = w.parse().unwrap_or(state.float_width),
            ("sort", sort) => {
                if let Some((at, kept)) = parse_sort(sort) {
                    state.sorts.insert(at, kept);
                }
            }
            _ => {}
        }
    }
    state
}

fn parse_sort(text: &str) -> Option<((String, bool), (Key, bool))> {
    let mut parts = text.splitn(4, ' ');
    let side = match parts.next()? {
        "page" => false,
        "drawer" => true,
        _ => return None,
    };
    let name = parts.next()?;
    let key = KEYS.iter().find(|(_, n)| *n == name)?.0;
    let last_first = match parts.next()? {
        "asc" => false,
        "desc" => true,
        _ => return None,
    };
    let tab = parts.next().filter(|t| !t.is_empty())?;
    Some(((tab.to_owned(), side), (key, last_first)))
}

const KEYS: [(Key, &str); 4] = [
    (Key::Title, "title"),
    (Key::Folder, "folder"),
    (Key::Tags, "tags"),
    (Key::Modified, "modified"),
];

pub fn render(state: &UiState) -> String {
    let drawer = if state.pinned { "pinned" } else { "floating" };
    let mut text = format!(
        "drawer = {drawer}\ndrawer-width = {}\ndrawer-float-width = {}\n",
        state.width.round(),
        state.float_width.round()
    );
    for ((tab, side), (key, last_first)) in &state.sorts {
        let place = if *side { "drawer" } else { "page" };
        let name = KEYS
            .iter()
            .find(|(k, _)| k == key)
            .map_or("title", |(_, n)| n);
        let order = if *last_first { "desc" } else { "asc" };
        text += &format!("sort = {place} {name} {order} {tab}\n");
    }
    text
}

pub(super) fn id(tab: &Tab) -> Option<String> {
    match tab {
        Tab::Home => Some("home".into()),
        Tab::Inbox => Some("inbox".into()),
        Tab::Notebook(root) => Some(format!("notebook:{}", runtime::encode_path(root))),
        Tab::View(_) => None,
    }
}

pub(super) fn sort(tab: &Tab, side: bool, cx: &App) -> Option<(Key, bool)> {
    let kept = cx.try_global::<Kept>()?;
    kept.state.sorts.get(&(id(tab)?, side)).copied()
}

pub(super) fn keep_sort(tab: &Tab, side: bool, sort: (Key, bool), cx: &mut App) {
    if let Some(id) = id(tab) {
        update(|s| _ = s.sorts.insert((id, side), sort), cx);
    }
}

pub fn load(cx: &mut App) {
    load_from(runtime::default_ui_path(), cx);
}

fn load_from(file: Option<PathBuf>, cx: &mut App) {
    let text = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
    let state = text.as_deref().map(parse).unwrap_or_default();
    cx.set_global(Kept { state, file });
}

#[cfg(test)]
pub(super) fn load_for_test(file: PathBuf, cx: &mut App) {
    load_from(Some(file), cx);
}

pub fn get(cx: &App) -> UiState {
    cx.try_global::<Kept>()
        .map(|k| k.state.clone())
        .unwrap_or_default()
}

pub fn update(change: impl FnOnce(&mut UiState), cx: &mut App) {
    let kept = cx.default_global::<Kept>();
    let mut state = kept.state.clone();
    change(&mut state);
    if state == kept.state {
        return;
    }
    let file = kept.file.clone();
    cx.global_mut::<Kept>().state = state.clone();
    if let Some(file) = file {
        let text = render(&state);
        runtime::spawn_io(cx, move || {
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = runtime::atomic_write(&file, text.as_bytes()) {
                crate::report(format!("{}: {e}", file.display()));
            }
        })
        .detach();
    }
}
