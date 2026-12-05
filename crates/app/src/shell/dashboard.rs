//! The dashboard: the notes opened lately, newest first, and a way to open others.
use super::registry::recent;
use gpui::{
    AppContext, Context, Entity, EventEmitter, FontWeight, IntoElement, ParentElement,
    PathPromptOptions, Render, SharedString, Styled, Subscription, Task, Window, div, px,
};
use note_page::style;
use std::path::{Path, PathBuf};
use ui_kit::{Column, ListEvent, ListState, Row, list};

/// What the person asks of the dashboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DashboardEvent {
    /// Open these notes: the first in this window, the others in their own.
    Open(Vec<PathBuf>),
}

pub struct Dashboard {
    pub(super) recent: Entity<ListState>,
    /// The recent notes, newest first, each with its title once read, else its file name.
    pub(super) named: Vec<(PathBuf, String)>,
    _events: Subscription,
    _work: Option<Task<()>>,
}

impl EventEmitter<DashboardEvent> for Dashboard {}

impl Dashboard {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let columns = vec![Column::fill("Title"), Column::fixed("Folder", 280.)];
        let list = cx.new(|cx| ListState::new(columns, cx));
        let notes: Vec<PathBuf> = recent(cx).0.into_iter().map(|n| n.path).collect();
        let named: Vec<(PathBuf, String)> = notes.iter().map(|p| (p.clone(), stem(p))).collect();
        list.update(cx, |l, cx| l.set_rows(&rows(&named), cx));
        let _events = cx.subscribe(&list, |_, _, event: &ListEvent, cx| {
            if let ListEvent::Open(id) = event
                && let Some(path) = runtime::decode_path(id)
            {
                cx.emit(DashboardEvent::Open(vec![path]));
            }
        });
        let titles = runtime::spawn_io(cx, move || {
            let title = |p: &PathBuf| notebook::read_title(p).unwrap_or_else(|_| stem(p));
            notes
                .iter()
                .map(|p| (p.clone(), title(p)))
                .collect::<Vec<_>>()
        });
        let titled = cx.spawn_in(window, async move |this, cx| {
            let named = titles.await;
            let _ = this.update(cx, |d, cx| {
                d.recent.update(cx, |l, cx| l.set_rows(&rows(&named), cx));
                d.named = named;
            });
        });
        Dashboard {
            recent: list,
            named,
            _events,
            _work: Some(titled),
        }
    }

    /// Give the keys to the list of notes.
    pub fn focus(dashboard: &Entity<Self>, window: &mut Window, cx: &mut gpui::App) {
        let list = dashboard.read(cx).recent.clone();
        list.update(cx, |l, cx| l.focus(window, cx));
    }

    /// Ask the OS for notes to open.
    fn open_files(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Open".into()),
        });
        self._work = Some(cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = this.update(cx, |_, cx| cx.emit(DashboardEvent::Open(paths)));
            }
        }));
    }
}

impl Render for Dashboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = style::palette();
        let open = ui_kit::Button::new("open-file", "Open file…", p)
            .on_click(cx.listener(|d, _, _, cx| d.open_files(cx)));
        let bar = div()
            .flex_none()
            .h(px(36.))
            .px(px(8.))
            .flex()
            .items_center()
            .justify_between()
            .font_family(style::SANS)
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(style::ink())
            .child("Recent notes")
            .child(open);
        let notes = list(&self.recent, p).empty("The notes you open show up here.");
        div()
            .size_full()
            .flex()
            .flex_col()
            .px(px(8.))
            .pb(px(8.))
            .child(bar)
            .child(div().flex_1().min_h_0().child(notes))
    }
}

/// One row a note: its title, and the folder it is in, under the home folder as `~`.
fn rows(named: &[(PathBuf, String)]) -> Vec<Row> {
    let row = |(path, title): &(PathBuf, String)| Row {
        id: SharedString::from(runtime::encode_path(path)),
        cells: vec![
            title.clone().into(),
            path.parent().map(shown).unwrap_or_default().into(),
        ],
        children: Vec::new(),
    };
    named.iter().map(row).collect()
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `dir` as a person reads it: under the home folder as `~`, with no `\\?\` before a Windows path.
fn shown(dir: &Path) -> String {
    let full = dir.to_string_lossy();
    let full = full.strip_prefix(r"\\?\").unwrap_or(&full);
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    match home.map(PathBuf::from) {
        Some(home) if !home.as_os_str().is_empty() => match Path::new(full).strip_prefix(&home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
            Ok(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
            Err(_) => full.to_owned(),
        },
        _ => full.to_owned(),
    }
}
