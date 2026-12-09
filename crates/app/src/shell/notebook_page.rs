//! A tab's page: its name, a filter, the list or the tree, and New note and New folder, above its notes.
use super::history::Listing;
pub(super) use super::notebook_tree::NotebookEvent;
use super::notebook_tree::NotebookTree;
use super::registry::names;
use super::shown;
use super::tabs::{self, Key};
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, px,
};
use note_page::style;
use std::path::PathBuf;
use ui_kit::{Button, Icon, Segmented, field};

pub struct NotebookPage {
    pub(super) tab: Key,
    name: String,
    folder: PathBuf,
    pub(super) tree: Option<Entity<NotebookTree>>,
    _events: Option<Subscription>,
}

impl EventEmitter<NotebookEvent> for NotebookPage {}

impl NotebookPage {
    /// The page as `listing` left it: its filter, the tree or the list, and the row selected.
    pub fn new(listing: Listing, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let spine = tabs::spine(cx);
        let reach = tabs::find(&listing.tab, &spine).reach(&spine);
        let name = match &listing.tab {
            Key::Notebook(root) => shown::notebook(root, &names(cx), shown::home().as_deref()),
            _ => "Inbox".to_owned(),
        };
        let tab = listing.tab.clone();
        let folder = reach.as_ref().map(|r| r.folder.clone()).unwrap_or_default();
        let tree = reach.map(|reach| cx.new(|cx| NotebookTree::new(listing, reach, window, cx)));
        let _events = tree
            .as_ref()
            .map(|t| cx.subscribe(t, |_, _, e: &NotebookEvent, cx| cx.emit(e.clone())));
        NotebookPage {
            tab,
            name,
            folder,
            tree,
            _events,
        }
    }

    /// The page as it is now, for the trail to put back.
    pub fn listing(&self, cx: &App) -> Listing {
        match &self.tree {
            Some(tree) => tree.read(cx).listing(cx),
            None => Listing::of(self.tab.clone()),
        }
    }

    /// Give the keys to the list, or to the filter while the list is empty.
    pub fn focus(page: &Entity<Self>, window: &mut Window, cx: &mut App) {
        if let Some(tree) = page.read(cx).tree.clone() {
            NotebookTree::focus(&tree, window, cx);
        }
    }

    fn view_button(
        tree: &Entity<NotebookTree>,
        id: &'static str,
        icon: Icon,
        name: &'static str,
        to: bool,
        cx: &App,
    ) -> Button {
        let on = tree.read(cx).tree() == to;
        let tree = tree.clone();
        Button::new(id, "", style::palette())
            .icon(icon)
            .label(name)
            .on(on)
            .on_click(move |_, _, cx| tree.update(cx, |t, cx| t.set_tree(to, cx)))
    }

    fn new_button(
        tree: &Entity<NotebookTree>,
        id: &'static str,
        text: &'static str,
        icon: Icon,
        folder: bool,
    ) -> Button {
        let tree = tree.clone();
        Button::new(id, text, style::palette())
            .icon(icon)
            .on_click(move |_, window, cx| {
                tree.update(cx, |t, cx| {
                    let dir = t.target_dir(cx);
                    match folder {
                        true => t.new_folder(dir, cx),
                        false => t.new_note(dir, window, cx),
                    }
                })
            })
    }
}

pub(super) const NO_NOTEBOOK: &str = "New notes go to an inbox/ folder in your first notebook. Add a notebook with the + tab at the foot of the spine.";

impl Render for NotebookPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = style::palette();
        let folder = self.folder.clone();
        let name = Button::new("notebook-name", self.name.clone(), p)
            .on_click(move |_, _, cx| cx.reveal_path(&folder));
        let page = div()
            .size_full()
            .flex()
            .flex_col()
            .px(px(8.))
            .pb(px(8.))
            .font_family(style::SANS)
            .text_size(px(13.));
        let bar = div()
            .flex_none()
            .h(px(36.))
            .px(px(4.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_none().child(name));
        let Some(tree) = self.tree.clone() else {
            let empty = div()
                .p(px(12.))
                .text_color(style::muted())
                .child(NO_NOTEBOOK);
            return page.child(bar).child(empty);
        };
        let view = Segmented::new("view", "View", p)
            .tabs()
            .item(Self::view_button(
                &tree,
                "view-list",
                Icon::List,
                "List",
                false,
                cx,
            ))
            .item(Self::view_button(
                &tree,
                "view-tree",
                Icon::ListTree,
                "Tree, by folder",
                true,
                cx,
            ));
        let (filter, failure) = {
            let t = tree.read(cx);
            (t.filter.clone(), t.failure())
        };
        let bar = bar
            .child(failure)
            .child(div().w(px(240.)).child(field(&filter, &p, window, cx)))
            .child(div().flex_none().w(px(80.)).child(view))
            .child(Self::new_button(
                &tree,
                "new-note",
                "New note",
                Icon::Plus,
                false,
            ))
            .child(Self::new_button(
                &tree,
                "new-folder",
                "New folder",
                Icon::FolderPlus,
                true,
            ));
        page.child(bar).child(div().flex_1().min_h_0().child(tree))
    }
}
