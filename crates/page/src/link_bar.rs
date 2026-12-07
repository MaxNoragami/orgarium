//! The link bar: while the caret is in a link, or after resting the pointer on a closed link, a bar names where it leads and opens, copies, changes, or removes it.
use super::link_bar_place::Placed;
use super::links::Names;
use super::view::TextPage;
use crate::{PageEvent, style, style::card};
use gpui::{
    AnyElement, Bounds, ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement,
    Pixels, Point, Styled, Task, Window, deferred, div, prelude::FluentBuilder, px,
};
use org_text::Link;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;
use ui_kit::{Button, Icon, Probed};

/// How long the pointer rests on a closed link before the bar opens, and how long it may be away before it closes.
const HOVER_OPEN: Duration = Duration::from_millis(250);
const HOVER_CLOSE: Duration = Duration::from_millis(200);

/// Hover state for opening the link bar on a closed link without taking focus.
#[derive(Default)]
pub(crate) struct HoverBar {
    shown: Option<(Range<usize>, u64)>,
    pending: Option<Range<usize>>,
    over_bar: bool,
    closing: bool,
    timer: Option<Task<()>>,
    pub(crate) bar_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

/// Where `target` leads, as a person reads it: the title `names` gives the note it leads to, a file's name, a web address without its scheme, or the target as written.
pub fn destination(target: &str, names: Option<&Names>) -> String {
    if let Some(title) = names.and_then(|n| n(target)) {
        return title;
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
    /// The link at the caret, while nothing is selected, dragged, or completing.
    fn caret_bar_link(&self) -> Option<Link> {
        let dragging = (self.mouse_selection.as_ref()).is_some_and(|m| m.last.is_some());
        if !self.editor.sel.is_empty() || dragging || self.links.completion.is_some() {
            return None;
        }
        self.editor.link_at(self.editor.sel.head)
    }

    /// The closed link currently held open by hover, if still valid in the current revision.
    fn hover_bar_link(&self) -> Option<Link> {
        if self.has_overlay() || self.links.completion.is_some() {
            return None;
        }
        let (range, rev) = self.links.hover.shown.as_ref()?;
        if *rev != self.editor.note.revision() {
            return None;
        }
        self.editor
            .link_at(range.start)
            .filter(|l| l.range == *range)
    }

    /// The link the bar is for: the hovered link while hover holds it open, else the caret's link.
    fn bar_link(&self) -> Option<Link> {
        self.hover_bar_link().or_else(|| self.caret_bar_link())
    }

    /// The active link for drawing the bar, and whether it comes from the caret (as opposed to hover).
    fn active_bar_link(&self, focused: bool) -> Option<(Link, bool)> {
        if self.has_overlay() {
            return None;
        }
        if let Some(link) = self.hover_bar_link() {
            return Some((link, false));
        }
        focused
            .then(|| self.caret_bar_link())
            .flatten()
            .map(|l| (l, true))
    }

    /// Keep the cached destination in sync with the active bar link's target so render and blink frames do not re-query `names`.
    pub(crate) fn sync_bar_name(&mut self) {
        match self.bar_link() {
            Some(link) => {
                let _ = self.bar_destination(&link);
            }
            None => self.links.bar_name = None,
        }
    }

    /// The resolved destination for `link`, reusing the cached lookup while its target and `names` stay unchanged.
    fn bar_destination(&mut self, link: &Link) -> String {
        if let Some((target, shown)) = &self.links.bar_name
            && target == &link.target
        {
            return shown.clone();
        }
        let shown = destination(&link.target, self.links.names.as_ref());
        self.links.bar_name = Some((link.target.clone(), shown.clone()));
        shown
    }

    /// What the link bar says its link leads to, if it shows (for tests and tools).
    pub fn link_destination(&self) -> Option<String> {
        let link = self.bar_link()?;
        if let Some((target, shown)) = &self.links.bar_name
            && target == &link.target
        {
            return Some(shown.clone());
        }
        Some(destination(&link.target, self.links.names.as_ref()))
    }

    pub(crate) fn copy_link(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.editor.link_at(self.editor.sel.head) {
            cx.write_to_clipboard(ClipboardItem::new_string(copied(&link, self.text())));
        }
    }

    fn open_bar_link(&self, cx: &mut Context<Self>) {
        if self.has_overlay() {
            return;
        }
        if let Some(link) = self.bar_link() {
            cx.emit(PageEvent::Open(link.target));
        }
    }

    fn copy_bar_link(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.bar_link() {
            cx.write_to_clipboard(ClipboardItem::new_string(copied(&link, self.text())));
        }
    }

    fn edit_bar_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_overlay() {
            return;
        }
        if let Some(link) = self.bar_link() {
            self.select_link_target(&link, window, cx);
        }
    }

    fn remove_bar_link(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.hover_bar_link() {
            self.clear_hover_bar();
            self.edit(cx, |e| e.remove_link_at(&link));
        } else {
            self.edit(cx, |e| e.remove_link());
        }
    }

    /// Drop any hover-opened link bar and pending hover timers.
    pub(crate) fn clear_hover_bar(&mut self) {
        self.links.hover.shown = None;
        self.links.hover.pending = None;
        self.links.hover.over_bar = false;
        self.links.hover.closing = false;
        self.links.hover.timer = None;
    }

    /// The closed link directly under window point `p`, if any: neither revealed nor already the caret's link.
    fn closed_link_under(&self, p: Point<Pixels>) -> Option<Link> {
        let hit = self.layout.text_char_at(self.to_page(p), false)?;
        let link = self
            .editor
            .link_at(hit.start)
            .filter(|l| l.range.contains(&hit.start))?;
        let revealed = self
            .layout
            .revealed
            .contains(&(link.range.start, link.range.end));
        let at_caret = self.caret_bar_link().is_some_and(|c| c.range == link.range);
        (!revealed && !at_caret).then_some(link)
    }

    /// Track pointer movement over closed links and the hover bar.
    pub(crate) fn hover_link(
        &mut self,
        page_point: Option<Point<Pixels>>,
        window_pos: Point<Pixels>,
        dragging: bool,
        cx: &mut Context<Self>,
    ) {
        if dragging || self.has_overlay() || self.links.completion.is_some() {
            if self.links.hover.shown.is_some() || self.links.hover.pending.is_some() {
                self.clear_hover_bar();
                self.sync_bar_name();
                cx.notify();
            }
            return;
        }
        let on_bar = self
            .links
            .hover
            .bar_bounds
            .get()
            .map_or(self.links.hover.over_bar, |b| b.contains(&window_pos));
        if !on_bar {
            self.links.hover.over_bar = false;
        }
        if on_bar && self.hover_bar_link().is_some() {
            self.links.hover.pending = None;
            self.links.hover.closing = false;
            self.links.hover.timer = None;
            return;
        }
        if let Some(link) = page_point.and_then(|p| self.closed_link_under(p)) {
            if self
                .hover_bar_link()
                .is_some_and(|shown| shown.range == link.range)
            {
                self.links.hover.pending = None;
                self.links.hover.closing = false;
                self.links.hover.timer = None;
                return;
            }
            if self.links.hover.pending.as_ref() != Some(&link.range) {
                self.schedule_hover_open(link.range, cx);
            }
            return;
        }
        self.links.hover.pending = None;
        if self.hover_bar_link().is_some() {
            self.schedule_hover_close(cx);
        } else {
            self.links.hover.closing = false;
            self.links.hover.timer = None;
        }
    }

    /// Called by the bar's `HoverZone` when the pointer enters or leaves the bar.
    fn bar_hover(&mut self, over: bool, cx: &mut Context<Self>) {
        self.links.hover.over_bar = over;
        if over {
            self.links.hover.pending = None;
            self.links.hover.closing = false;
            self.links.hover.timer = None;
            return;
        }
        let on_link = self.hover_bar_link().is_some_and(|shown| {
            self.pointer
                .and_then(|p| self.closed_link_under(p))
                .is_some_and(|l| l.range == shown.range)
        });
        if !on_link && self.hover_bar_link().is_some() {
            self.schedule_hover_close(cx);
        }
    }

    fn schedule_hover_open(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.links.hover.pending = Some(range.clone());
        self.links.hover.closing = false;
        self.links.hover.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOVER_OPEN).await;
            let _ = this.update(cx, |v, cx| v.open_hovered_link(range, cx));
        }));
    }

    fn open_hovered_link(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        if self.links.hover.pending.as_ref() != Some(&range)
            || self.has_overlay()
            || self.links.completion.is_some()
        {
            return;
        }
        let still_on = self
            .pointer
            .and_then(|p| self.closed_link_under(p))
            .is_some_and(|l| l.range == range);
        self.links.hover.pending = None;
        self.links.hover.timer = None;
        if !still_on {
            if self.hover_bar_link().is_some() {
                self.schedule_hover_close(cx);
            }
            return;
        }
        let rev = self.editor.note.revision();
        self.links.hover.shown = Some((range, rev));
        self.links.hover.closing = false;
        self.sync_bar_name();
        cx.notify();
    }

    fn schedule_hover_close(&mut self, cx: &mut Context<Self>) {
        if self.links.hover.closing {
            return;
        }
        self.links.hover.closing = true;
        self.links.hover.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOVER_CLOSE).await;
            let _ = this.update(cx, |v, cx| v.close_hovered_link(cx));
        }));
    }

    fn close_hovered_link(&mut self, cx: &mut Context<Self>) {
        if !self.links.hover.closing {
            return;
        }
        self.links.hover.closing = false;
        self.links.hover.timer = None;
        if self.links.hover.over_bar {
            return;
        }
        let still_on = self.hover_bar_link().is_some_and(|shown| {
            self.pointer
                .and_then(|p| self.closed_link_under(p))
                .is_some_and(|l| l.range == shown.range)
        });
        if still_on {
            return;
        }
        if self.links.hover.shown.take().is_some() {
            self.sync_bar_name();
            cx.notify();
        }
    }

    /// The bar, placed in deferred `prepaint` from the current frame's layout. Its buttons take no focus, so a press leaves the caret and focus where they are.
    pub(crate) fn link_bar(&mut self, focused: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (link, from_caret) = self.active_bar_link(focused)?;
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
        let shown = self.bar_destination(&link);
        let bar = card()
            .flex()
            .items_center()
            .gap_1()
            .p_1()
            .pl_2()
            .max_w(px(460.))
            .surfaced()
            .probe("link-bar")
            .note(|| format!("link-bar: {shown}").into())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .note(|| "link-bar label".into())
                    .child(shown),
            )
            .child(
                button("link-open", Icon::ExternalLink, "Open link", "Enter")
                    .on_click(cx.listener(|v, _, _, cx| v.open_bar_link(cx))),
            )
            .child(
                button("link-copy", Icon::Copy, "Copy link", "Shift+C")
                    .on_click(cx.listener(|v, _, _, cx| v.copy_bar_link(cx))),
            )
            .child(
                button("link-edit", Icon::Pencil, "Change target", "K")
                    .on_click(cx.listener(|v, _, w, cx| v.edit_bar_link(w, cx))),
            )
            .when(!link.plain, |d| {
                d.child(
                    button("link-remove", Icon::Unlink, "Remove link", "Shift+K")
                        .on_click(cx.listener(|v, _, _, cx| v.remove_bar_link(cx))),
                )
            })
            .block_mouse_except_scroll();
        let page = cx.entity();
        let zone = ui_kit::hover_zone("link-bar-zone", move |over, _, cx| {
            page.update(cx, |v, cx| v.bar_hover(over, cx));
        })
        .child(bar);
        let placed = Placed::new(
            cx.entity(),
            link,
            from_caret,
            self.links.hover.bar_bounds.clone(),
            zone.into_any_element(),
        );
        Some(deferred(placed).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destinations_read_as_a_person_names_them() {
        let names: Names =
            std::rc::Rc::new(|t: &str| (t == "id:abc").then(|| "Trip plans".to_owned()));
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
            assert_eq!(destination(target, Some(&names)), shown, "{target}");
        }
    }
}
