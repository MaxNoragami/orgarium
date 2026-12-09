use super::frame::{Frame, Shown};
use super::notebook_tree::NotebookTree;
use super::spine_tabs;
use gpui::{Context, Entity, Window};
use runtime::spine::Key;

impl Frame {
    pub(super) fn new_note(&mut self, tab: Key, window: &mut Window, cx: &mut Context<Self>) {
        let spine = spine_tabs::spine(cx);
        let from = runtime::spine::find(&tab, &spine);
        let Some(inbox) = from.inbox_in(&spine) else {
            return self.show_page(Key::Inbox, window, cx);
        };
        let dir = inbox.path();
        let reaches = from
            .reach(&spine)
            .is_some_and(|r| dir.starts_with(&r.folder));
        let into = if reaches { tab } else { Key::Inbox };
        let tree = match self.page_tree(&into, cx) {
            Some(tree) => Some(tree),
            None if self.on_page() => {
                self.show_page(into.clone(), window, cx);
                self.history.pass();
                self.page_tree(&into, cx)
            }
            None => self.drawer_on(&into, window, cx),
        };
        if let Some(tree) = tree {
            tree.update(cx, |t, cx| t.new_note(dir, window, cx));
        }
    }

    fn page_tree(&self, tab: &Key, cx: &gpui::App) -> Option<Entity<NotebookTree>> {
        match &self.shown {
            Shown::Notebook(page) if page.read(cx).tab == *tab => Some(page.read(cx).tree.clone()),
            _ => None,
        }
    }

    fn drawer_on(
        &mut self,
        tab: &Key,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<NotebookTree>> {
        self.choose(tab, window, cx);
        if !self.docks(window) {
            (self.drawer.open, self.drawer.peeking) = (true, false);
        }
        self.lock_drawer();
        cx.notify();
        let tree = self.drawer.tree()?;
        NotebookTree::focus(&tree, window, cx);
        Some(tree)
    }
}
