//! How a list draws: its column titles and its rows, each drawn by `row`.
use super::row::row;
use super::{
    ARROW, BUTTON, Column, Editing, GAP, ListEvent, ListState, Menu, Open, ROW, Remove, Rename,
    TITLE_PAD, drag,
};
use crate::{Button, Icon, Palette, Probed};
use gpui::{
    App, Entity, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, StyleRefinement, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_base::{Scrollbar, Tree};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

/// The list `state` draws, in the colours of `p`.
#[derive(IntoElement)]
pub struct List {
    state: Entity<ListState>,
    p: Palette,
    empty: SharedString,
    name: SharedString,
    menu: bool,
    removable: bool,
    by_key: bool,
    movable: bool,
    headless: bool,
    open_on_click: bool,
}

/// Draw `state` in `p`.
pub fn list(state: &Entity<ListState>, p: Palette) -> List {
    List {
        state: state.clone(),
        p,
        empty: SharedString::default(),
        name: SharedString::default(),
        menu: false,
        removable: false,
        by_key: false,
        movable: false,
        headless: false,
        open_on_click: false,
    }
}

impl List {
    /// A name for the list's titles and rows, such as `recent-column-0`, where a window draws more than one list.
    pub fn named(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    /// Rows have commands: a ⋯ under the pointer and on the selected row, a right click, and Shift+F10 show them.
    pub fn with_menu(mut self) -> Self {
        self.menu = true;
        self
    }

    /// Rows can be taken away: a × under the pointer and on the selected row, and Delete.
    pub fn removable(mut self) -> Self {
        self.removable = true;
        self
    }

    /// Delete removes rows, with no × button.
    pub fn removable_by_key(mut self) -> Self {
        self.by_key = true;
        self
    }

    /// Rows can be dragged onto folders, or to the space below the rows for the top level.
    pub fn movable(mut self) -> Self {
        self.movable = true;
        self
    }

    /// No column titles, as in a sidebar.
    pub fn headless(mut self) -> Self {
        self.headless = true;
        self
    }

    /// One click opens a row that is not a folder, as in a sidebar. A folder opens or closes on one click anyway.
    pub fn open_on_click(mut self) -> Self {
        self.open_on_click = true;
        self
    }

    /// What the list says when it has no rows.
    pub fn empty(mut self, text: impl Into<SharedString>) -> Self {
        self.empty = text.into();
        self
    }
}

/// What every row of one list draws with.
#[derive(Clone)]
pub(super) struct Look {
    pub(super) columns: Rc<Vec<Column>>,
    pub(super) p: Palette,
    pub(super) name: SharedString,
    pub(super) menu: bool,
    pub(super) removable: bool,
    pub(super) movable: bool,
    pub(super) open_on_click: bool,
    /// Whether any row has an icon, so the first title leaves room for it.
    pub(super) icons: bool,
    pub(super) editing: Rc<RefCell<Option<Editing>>>,
    pub(super) expanded: Rc<RefCell<HashSet<SharedString>>>,
    pub(super) anchor: Rc<std::cell::Cell<Option<gpui::Point<gpui::Pixels>>>>,
}

impl Look {
    /// How wide the buttons at the end of a row are, together.
    pub(super) fn buttons(&self) -> f32 {
        BUTTON * (self.menu as u8 + self.removable as u8) as f32
    }
}

impl RenderOnce for List {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = self.p;
        let s = self.state.read(cx);
        let (tree, drawn, sort) = (s.tree.clone(), s.drawn.clone(), s.sort);
        let icons = drawn.borrow().values().any(|d| d.icon.is_some());
        let look = Look {
            columns: s.columns.clone(),
            p,
            name: self.name.clone(),
            menu: self.menu,
            removable: self.removable,
            movable: self.movable,
            open_on_click: self.open_on_click,
            icons,
            editing: s.editing.clone(),
            expanded: s.expanded.clone(),
            anchor: s.anchor.clone(),
        };
        let has_rows = tree.read(cx).entry(0).is_some();
        let scroll = tree.read(cx).scroll_handle().clone();
        let header = header(&self.state, &look, sort);
        let state = self.state.clone();
        let within = s.within.clone();
        let current = s.current.clone();
        let focused = s.held || within.contains_focused(window, cx);
        let edit_field = look.editing.borrow().as_ref().map(|e| e.field.clone());
        if let Some(f) = edit_field {
            crate::field::apply_style(&f, &p, cx);
        }
        let rows = Tree::new(&tree)
            .size_full()
            .list_style(StyleRefinement::default().size_full())
            .item(move |_, entry, at, _, _| {
                let drawn = drawn
                    .borrow()
                    .get(&entry.item().id)
                    .cloned()
                    .unwrap_or_default();
                // With the keys, the selection is marked; without, the row of what the window shows, faintly.
                let selected = focused && at.is_selected();
                let here = !focused && current.as_ref() == Some(&entry.item().id);
                row(entry, (selected, here), &drawn, &state, &look).into_any_element()
            });
        // An empty list still draws its tree, under the words, so it keeps the keys.
        let empty = (!has_rows).then(|| {
            div()
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(p.muted)
                .child(self.empty)
        });
        // A click on no row selects none; a row's own click stops here.
        let clear = self.state.downgrade();
        let body_name = named(&self.name, "body".into());
        let body = div()
            .id(body_name.clone())
            .probe(body_name)
            .flex_1()
            .min_h_0()
            .relative()
            .on_click(move |_, _, cx| _ = clear.update(cx, |s, cx| s.clear_selection(cx)))
            .child(rows)
            .children(has_rows.then(|| Scrollbar::vertical(&scroll)))
            .children(empty)
            .when(self.movable, |d| drag::top(d, &self.state));
        let (menu, removable) = (self.menu, self.removable || self.by_key);
        // With no row selected, Down starts at the first row and Up at the last, rather than one past them.
        let (down, up, right, left) = (
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
        );
        div()
            .track_focus(&within)
            .capture_action(move |_: &gpui_base::actions::SelectDown, _, cx| {
                down.update(cx, |s, cx| s.select_end(false, cx));
            })
            .capture_action(move |_: &gpui_base::actions::SelectUp, _, cx| {
                up.update(cx, |s, cx| s.select_end(true, cx));
            })
            .capture_action(move |_: &gpui_base::actions::SelectRight, _, cx| {
                right.update(cx, |s, cx| s.arrow_empty_folder(true, cx));
            })
            .capture_action(move |_: &gpui_base::actions::SelectLeft, _, cx| {
                left.update(cx, |s, cx| s.arrow_empty_folder(false, cx));
            })
            .size_full()
            .flex()
            .flex_col()
            .font_family(p.font)
            .text_size(px(13.))
            .text_color(p.ink)
            .on_action(
                window.listener_for(&self.state, |s, _: &Open, w, cx| s.open_selected(w, cx)),
            )
            .on_action(window.listener_for(&self.state, |s, _: &Rename, _, cx| {
                s.ask(|id, _| Some(ListEvent::Rename(id)), cx)
            }))
            .on_action(
                window.listener_for(&self.state, move |s, _: &Remove, _, cx| {
                    s.ask(|id, _| removable.then_some(ListEvent::Remove(id)), cx)
                }),
            )
            .on_action(window.listener_for(&self.state, move |s, _: &Menu, _, cx| {
                s.ask(|id, at| menu.then_some(ListEvent::Menu { id, at: at? }), cx)
            }))
            .on_action(
                window.listener_for(&self.state, |s, _: &crate::field::Escape, w, cx| {
                    s.cancel_editing(w, cx)
                }),
            )
            .when(!self.headless, |d| d.child(header))
            .child(body)
    }
}

/// The column titles: each a button that asks to sort by its column, the sorted one with its arrow.
fn header(
    state: &Entity<ListState>,
    look: &Look,
    sort: Option<(usize, bool)>,
) -> impl IntoElement + use<> {
    let (p, name) = (look.p, look.name.as_ref());
    let titles = look.columns.iter().enumerate().map(|(i, c)| {
        let arrow = match sort {
            Some((at, true)) if at == i => Some(Icon::ChevronDown),
            Some((at, false)) if at == i => Some(Icon::ChevronUp),
            _ => None,
        };
        let weak = state.downgrade();
        let title = Button::new(named(name, format!("column-{i}")), c.title.clone(), p)
            .when_some(arrow, Button::end_icon)
            .tab_stop(false)
            .px(px(TITLE_PAD))
            .on_click(move |_, _, cx| _ = weak.update(cx, |_, cx| cx.emit(ListEvent::Sort(i))));
        sized(div(), c, 2. * TITLE_PAD)
            .mx(px(-TITLE_PAD))
            .flex()
            .when(c.end, |d| d.justify_end())
            .when(i == 0, |d| d.pl(px(lead(look.icons))))
            .child(title)
    });
    div()
        .flex_none()
        .h(px(ROW + 4.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(GAP))
        .border_b_1()
        .border_color(p.edge)
        .text_color(p.muted)
        .children(titles)
        .when(look.buttons() > 0., |d| {
            d.child(div().flex_none().w(px(look.buttons())))
        })
}

/// `el` as wide as `column` says, and `more` wider if it is fixed.
pub(super) fn sized<E: Styled>(el: E, column: &Column, more: f32) -> E {
    match column.width {
        Some(w) => el.w(px(w + more)).flex_none(),
        None => el.flex_1().min_w_0(),
    }
}

pub(super) const ICON: f32 = 14.;
pub(super) const ICON_GAP: f32 = 6.;

/// How far the first column's text sits in on a top-level row.
fn lead(icons: bool) -> f32 {
    match icons {
        true => ARROW + ICON + ICON_GAP,
        false => ARROW,
    }
}

/// `what` under the list's name, if it has one.
pub(super) fn named(list: &str, what: String) -> SharedString {
    match list {
        "" => what.into(),
        list => format!("{list}-{what}").into(),
    }
}
