use super::files;
use super::frame::{Frame, Shown};
use super::registry::names;
use super::shown;
use super::tabs::{self, Key};
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Styled, Subscription, Window, div, px,
};
use note_page::style;
use std::path::PathBuf;
use ui_kit::{InputEvent, InputState};

pub(super) struct Draft {
    pub title: Entity<InputState>,
    root: PathBuf,
    dir: PathBuf,
    pub place: String,
    tab: Key,
    error: Option<String>,
    _events: Subscription,
}

impl Frame {
    pub(super) fn new_note(&mut self, tab: Key, window: &mut Window, cx: &mut Context<Self>) {
        let spine = tabs::spine(cx);
        let from = tabs::find(&tab, &spine);
        let Some(inbox) = from.inbox_in(&spine) else {
            return self.show_page(Key::Inbox, window, cx);
        };
        let dir = inbox.path();
        if let Some(tree) = self.tree_on_screen(&tab, window, cx)
            && tree.read(cx).lists(&dir)
        {
            return tree.update(cx, |t, cx| t.new_note(dir, window, cx));
        }
        let (place, into) = match &tab {
            Key::Notebook(root) => {
                let names = names(cx);
                (
                    shown::notebook(root, &names, shown::home().as_deref()),
                    tab.clone(),
                )
            }
            _ => ("Inbox".to_owned(), Key::Inbox),
        };
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("Title"));
        let _events = cx.subscribe_in(&title, window, |f, _, e: &InputEvent, w, cx| {
            if let InputEvent::PressEnter { .. } = e {
                f.commit_draft(w, cx);
            }
        });
        title.update(cx, |t, cx| t.focus(window, cx));
        (self.drawer.open, self.drawer.peeking) = (false, false);
        self.draft = Some(Draft {
            title,
            root: inbox.notebook,
            dir,
            place,
            tab: into,
            error: None,
            _events,
        });
        cx.notify();
    }
    fn tree_on_screen(
        &self,
        tab: &Key,
        window: &Window,
        cx: &gpui::App,
    ) -> Option<Entity<super::notebook_tree::NotebookTree>> {
        match &self.shown {
            Shown::Notebook(page) if page.read(cx).tab == *tab => page.read(cx).tree.clone(),
            _ if self.drawer_shown(window) && self.drawer.chosen == *tab => self.drawer.tree(),
            _ => None,
        }
    }

    fn commit_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = &self.draft else {
            return;
        };
        let raw = draft.title.read(cx).value().to_string();
        let (root, dir, tab) = (draft.root.clone(), draft.dir.clone(), draft.tab.clone());
        let Some(made) = files::name_new_note(root, dir, &raw, cx) else {
            return self.cancel_draft(window, cx);
        };
        self.work = Some(cx.spawn_in(window, async move |this, cx| {
            let made = made.await;
            let _ = this.update_in(cx, |f, window, cx| match made {
                Ok(path) => {
                    f.draft = None;
                    f.open_from(path, tab, window, cx);
                }
                Err(e) => {
                    if let Some(d) = &mut f.draft {
                        d.error = Some(e);
                    }
                    cx.notify();
                }
            });
        }));
    }
    pub(super) fn cancel_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft.take().is_some() {
            self.focus_page(window, cx);
        }
    }
    pub(super) fn draft_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(draft) = self.draft.as_ref() else {
            return div().into_any_element();
        };
        let p = style::palette();
        let error = draft
            .error
            .clone()
            .map(|e| div().text_color(style::warn()).child(e));
        div()
            .size_full()
            .bg(style::paper())
            .px(px(48.))
            .pt(px(32.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .on_action(cx.listener(|f, _: &ui_kit::field::Escape, w, cx| f.cancel_draft(w, cx)))
            .child(ui_kit::title_field(&draft.title, &p, 24., cx))
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(style::muted())
                    .child("Enter makes the note. Escape leaves no file."),
            )
            .children(error)
            .into_any_element()
    }
}
