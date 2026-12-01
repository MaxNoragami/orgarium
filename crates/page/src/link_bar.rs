//! The link bar: while the caret is in a link, a bar under it says where the link leads and opens, copies, changes, or removes it.
use super::view::TextPage;
use crate::style::card;
use crate::{NoteRef, style};
use gpui::{
    ClipboardItem, Context, ParentElement, Pixels, Point, Styled, div, point,
    prelude::FluentBuilder, px,
};
use org_text::Link;
use ui_kit::{Button, Icon};

/// Where `target` leads, as a person reads it: a note's title, a file's name, a web address without its scheme, or the target as written.
pub fn destination(target: &str, notes: &[NoteRef]) -> String {
    if let Some(note) = notes.iter().find(|n| n.target == target) {
        return note.title.to_string();
    }
    if target.starts_with("id:") {
        return "No such note".to_owned();
    }
    if let Some(path) = target.strip_prefix("file:") {
        let path = path.split("::").next().unwrap_or(path);
        let name = std::path::Path::new(path).file_name();
        return name.map_or(path.to_owned(), |n| n.to_string_lossy().into_owned());
    }
    let web = ["https://", "http://"]
        .iter()
        .find_map(|scheme| target.strip_prefix(scheme));
    if let Some(rest) = web {
        let rest = rest.split(['?', '#']).next().unwrap_or(rest);
        let rest = rest.strip_prefix("www.").unwrap_or(rest);
        return rest.trim_end_matches('/').to_owned();
    }
    target.strip_prefix("mailto:").unwrap_or(target).to_owned()
}

/// What Copy link puts on the clipboard: a web address as it is, any other link as its Org text, which pastes back as the same link.
fn copied(link: &Link, text: &str) -> String {
    if link.target.starts_with("https://") || link.target.starts_with("http://") {
        link.target.clone()
    } else {
        text[link.range.clone()].to_owned()
    }
}

impl TextPage {
    /// The link the bar is for: the one the caret is in, while nothing is selected or dragged.
    fn bar_link(&self) -> Option<Link> {
        let dragging = (self.mouse_selection.as_ref()).is_some_and(|m| m.last.is_some());
        if !self.editor.sel.is_empty() || dragging {
            return None;
        }
        self.editor.link_at(self.editor.sel.head)
    }

    /// What the link bar says the link at the caret leads to, if it shows (for tests and tools).
    pub fn link_destination(&self) -> Option<String> {
        let link = self.bar_link()?;
        Some(destination(&link.target, &self.links.notes))
    }

    pub(crate) fn copy_link(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.editor.link_at(self.editor.sel.head) {
            cx.write_to_clipboard(ClipboardItem::new_string(copied(&link, self.text())));
        }
    }

    /// Under the caret's row, from the link's start when that is on the row.
    fn bar_anchor(&self, link: &Link) -> Option<Point<Pixels>> {
        let (caret, h) = self.layout.caret_at(self.head())?;
        let start = self.layout.caret(link.range.start).map(|(p, _)| p);
        let x = start.filter(|p| p.y == caret.y).map_or(caret.x, |p| p.x);
        self.in_view(point(x, caret.y + h))
    }

    /// The bar and where it goes. Its buttons take no focus, so a press leaves the caret, and the bar, where they are.
    pub(crate) fn link_bar(&self, cx: &mut Context<Self>) -> Option<(gpui::Div, Point<Pixels>)> {
        let link = self.bar_link()?;
        let at = self.bar_anchor(&link)?;
        let m = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let button = |id: &'static str, icon: Icon, label: &'static str, key: &str| {
            Button::new(id, "", style::palette())
                .icon(icon)
                .label(label)
                .about(format!("{label} ({m}+{key})"))
                .focusable(false)
        };
        let shown = destination(&link.target, &self.links.notes);
        let bar = card()
            .flex()
            .items_center()
            .gap_1()
            .p_1()
            .pl_2()
            .max_w(px(460.))
            .child(ui_kit::probe::note(format!("link-bar: {shown}")))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(shown),
            )
            .child(
                button("link-open", Icon::ExternalLink, "Open link", "Enter")
                    .on_click(cx.listener(|v, _, _, cx| v.open_link(cx))),
            )
            .child(
                button("link-copy", Icon::Copy, "Copy link", "Shift+C")
                    .on_click(cx.listener(|v, _, _, cx| v.copy_link(cx))),
            )
            .child(
                button("link-edit", Icon::Pencil, "Change target", "K")
                    .on_click(cx.listener(|v, _, w, cx| v.edit_link(w, cx))),
            )
            .when(!link.plain, |d| {
                d.child(
                    button("link-remove", Icon::Unlink, "Remove link", "Shift+K")
                        .on_click(cx.listener(|v, _, _, cx| v.edit(cx, |e| e.remove_link()))),
                )
            });
        Some((bar, at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destinations_read_as_a_person_names_them() {
        let notes = [NoteRef {
            title: "Trip plans".into(),
            target: "id:abc".into(),
            detail: "".into(),
        }];
        let cases = [
            ("id:abc", "Trip plans"),
            ("id:gone", "No such note"),
            ("file:notes/trip.org::*Day one", "trip.org"),
            ("file:~/a b.org", "a b.org"),
            ("https://www.example.org/a/b/?q=1#top", "example.org/a/b"),
            ("http://example.org", "example.org"),
            ("mailto:someone@example.org", "someone@example.org"),
            ("elisp:(foo)", "elisp:(foo)"),
        ];
        for (target, shown) in cases {
            assert_eq!(destination(target, &notes), shown, "{target}");
        }
    }
}
