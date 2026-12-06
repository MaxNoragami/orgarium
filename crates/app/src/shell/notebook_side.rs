//! A notebook's page drawn as a note's sidebar: its name, New note and New folder, and its tree by title.
use super::notebook_page::{NotebookEvent, NotebookPage};
use super::shown;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};
use note_page::style;
use ui_kit::{Button, Icon, list};

impl NotebookPage {
    pub(super) fn render_side(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = style::palette();
        let quiet = ui_kit::Palette {
            ink: style::muted(),
            ..p
        };
        let folder = shown::folder(&self.root, shown::home().as_deref());
        let name = Button::new("sidebar-notebook", self.name.clone(), p)
            .about(format!("{folder}: open the notebook's page"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(NotebookEvent::ShowPage)));
        let (note_dir, folder_dir) = (self.root.clone(), self.root.clone());
        let new_note = Button::new("sidebar-new-note", "", quiet)
            .icon(Icon::Plus)
            .label("New note")
            .on_click(cx.listener(move |p, _, _, cx| p.new_note(note_dir.clone(), cx)));
        let new_folder = Button::new("sidebar-new-folder", "", quiet)
            .icon(Icon::FolderPlus)
            .label("New folder")
            .on_click(cx.listener(move |p, _, _, cx| p.new_folder(folder_dir.clone(), cx)));
        let bar = div()
            .flex_none()
            .h(px(36.))
            .flex()
            .items_center()
            .gap(px(2.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .child(name),
            )
            .child(new_note)
            .child(new_folder);
        let error = self.error.clone().map(|e| {
            div()
                .flex_none()
                .px(px(8.))
                .pb(px(4.))
                .text_size(px(12.))
                .text_color(style::warn())
                .child(e)
        });
        let notes = list(&self.list, p)
            .named("sidebar")
            .headless()
            .with_menu()
            .removable_by_key()
            .movable()
            .open_on_click()
            .empty(self.empty(cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .px(px(4.))
            .pb(px(8.))
            .font_family(style::SANS)
            .text_size(px(13.))
            .child(bar)
            .children(error)
            .child(div().flex_1().min_h_0().child(notes))
            .children(self.menu.as_ref().map(|m| m.menu.clone()))
            .into_any_element()
    }
}
