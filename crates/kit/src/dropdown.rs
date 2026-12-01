//! A dropdown: a button showing the current choice, which opens the
//! choices as a popover anchored under it. Up and Down move, Enter or
//! Space picks, Escape or a press outside closes it.
use crate::{Close, Down, Icon, Palette, Pick, Probed, Up, button::Button, raised};
use gpui::{
    App, Bounds, Entity, FocusHandle, Hsla, InteractiveElement, IntoElement, MouseDownEvent,
    ParentElement, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled,
    Window, anchored, canvas, deferred, div, prelude::FluentBuilder, px,
};
use std::rc::Rc;

/// Key context of an open dropdown's list.
pub const LIST: &str = "KitList";
/// Key context of a dropdown's button.
pub const DROPDOWN: &str = "KitDropdown";

/// One choice: named `id`, showing `label`, explained by `about`.
pub struct Item {
    pub id: SharedString,
    pub label: SharedString,
    pub about: Option<SharedString>,
    pub tint: Option<(Hsla, Hsla)>,
}

type PickHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Dropdown {
    id: SharedString,
    name: SharedString,
    palette: Palette,
    items: Vec<Item>,
    current: usize,
    /// Items shown but not pickable; their `about` says why.
    off: Vec<usize>,
    on_pick: Option<PickHandler>,
}

struct State {
    open: bool,
    at: usize,
    list: FocusHandle,
    button: FocusHandle,
    /// Where its button was drawn, so a press there toggles the list rather than closing it as a press outside.
    area: Bounds<Pixels>,
}

impl Dropdown {
    /// A dropdown named `id`, read out as `name`.
    pub fn new(
        id: impl Into<SharedString>,
        name: impl Into<SharedString>,
        palette: Palette,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            palette,
            items: Vec::new(),
            current: 0,
            off: Vec::new(),
            on_pick: None,
        }
    }

    pub fn item(mut self, item: Item) -> Self {
        self.items.push(item);
        self
    }

    /// Which item is the current choice.
    pub fn current(mut self, n: usize) -> Self {
        self.current = n;
        self
    }

    /// Show item `n` but let nothing pick it.
    pub fn disable(mut self, n: usize) -> Self {
        self.off.push(n);
        self
    }

    /// What picking item `n` does.
    pub fn on_pick(mut self, f: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(f));
        self
    }
}

fn open(state: &Entity<State>, open: bool, at: usize, window: &mut Window, cx: &mut App) {
    state.update(cx, |s, cx| {
        s.open = open;
        s.at = at;
        cx.notify();
    });
    let s = state.read(cx);
    let focus = if open { &s.list } else { &s.button };
    window.focus(&focus.clone(), cx);
}

fn pick(state: &Entity<State>, f: &Option<PickHandler>, n: usize, w: &mut Window, cx: &mut App) {
    open(state, false, n, w, cx);
    if let Some(f) = f {
        f(&n, w, cx);
    }
}

fn point(state: &Entity<State>, by: isize, n: usize, cx: &mut App) {
    state.update(cx, |s, cx| {
        s.at = (s.at as isize + by).rem_euclid(n.max(1) as isize) as usize;
        cx.notify();
    });
}

impl Dropdown {
    fn list(&self, state: &Entity<State>, cx: &mut App) -> impl IntoElement {
        let s = state.read(cx);
        let (at, focus) = (s.at, s.list.clone());
        let n = self.items.len();
        let p = self.palette;
        let rows = self.items.iter().enumerate().map(|(i, item)| {
            let (st, f) = (state.clone(), self.on_pick.clone());
            Button::new(item.id.clone(), item.label.clone(), p)
                .role(Role::MenuItemRadio)
                .focusable(false)
                .on(i == self.current)
                .justify_start()
                .disabled(self.off.contains(&i))
                .pointed(i == at)
                .when_some(item.tint, |b, t| b.tint(t))
                .when_some(item.about.clone(), |b, a| b.about(a))
                .on_click(move |_, w, cx| pick(&st, &f, i, w, cx))
        });
        let (s1, s2, s3, s4) = (state.clone(), state.clone(), state.clone(), state.clone());
        let f = self.on_pick.clone();
        let off = self.off.clone();
        let names = || self.items.iter().map(|i| i.id.clone()).collect();
        let list = raised(div(), &p)
            .id(SharedString::from(format!("{}-list", self.id)))
            .key_context(LIST)
            .track_focus(&focus)
            .role(Role::Menu)
            .aria_label(self.name.clone())
            .on_action(move |_: &Up, _, cx| point(&s1, -1, n, cx))
            .on_action(move |_: &Down, _, cx| point(&s2, 1, n, cx))
            .on_action(move |_: &Pick, w: &mut Window, cx: &mut App| {
                let at = s3.read(cx).at;
                if !off.contains(&at) {
                    pick(&s3, &f, at, w, cx)
                }
            })
            .on_action(move |_: &Close, w, cx| open(&s4, false, at, w, cx))
            .on_mouse_down_out({
                let st = state.clone();
                move |e: &MouseDownEvent, w: &mut Window, cx: &mut App| {
                    if !st.read(cx).area.contains(&e.position) {
                        open(&st, false, at, w, cx);
                    }
                }
            })
            .min_w(px(128.))
            .p(px(3.))
            .flex()
            .flex_col()
            .gap(px(1.))
            .popup(names)
            .children(rows)
            .surfaced()
            .occlude();
        div().absolute().top_full().left_0().pt(px(4.)).child(
            deferred(anchored().snap_to_window_with_margin(px(8.)).child(list)).with_priority(2),
        )
    }
}

impl RenderOnce for Dropdown {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx| State {
            open: false,
            at: 0,
            list: cx.focus_handle(),
            button: cx.focus_handle().tab_stop(true),
            area: Bounds::default(),
        });
        let (is_open, focus) = {
            let s = state.read(cx);
            (s.open, s.button.clone())
        };
        let current = self.items.get(self.current);
        let shown = current.map(|i| i.label.clone()).unwrap_or_default();
        let st = state.clone();
        let at = self.current;
        let button = Button::new(self.id.clone(), shown.clone(), self.palette)
            .end_icon(Icon::ChevronDown)
            .role(Role::ComboBox)
            .label(format!("{}: {shown}", self.name))
            .on(true)
            .expanded(is_open)
            .track_focus(&focus)
            .when_some(current.and_then(|i| i.tint), |b, t| b.tint(t))
            .when_some(current.and_then(|i| i.about.clone()), |b, a| b.about(a))
            .on_click(move |_, w, cx| {
                let now = st.read(cx).open;
                open(&st, !now, at, w, cx)
            });
        let (st, drawn) = (state.clone(), state.clone());
        let area = canvas(
            move |b, _, cx| drawn.update(cx, |s, _| s.area = b),
            |_, _, _, _| {},
        );
        div()
            .relative()
            .key_context(DROPDOWN)
            .on_action(move |_: &Down, w, cx| open(&st, true, at, w, cx))
            .child(button)
            .child(area.absolute().top_0().left_0().size_full())
            .when(is_open, |d| d.child(self.list(&state, cx)))
    }
}
