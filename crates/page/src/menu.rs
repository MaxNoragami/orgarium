//! State and priority choices shared by both pages.
use crate::chips::{self, ChipKind};
use crate::{Cancel, Down, Enter, PageView, Up, style};
use gpui::{
    AnyElement, Context, FocusHandle, Hsla, InteractiveElement, ParentElement, Pixels, Point,
    StatefulInteractiveElement, Window, div, point, px,
};
use org_model::{BlockKind, Document};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    Todo,
    Priority,
}

impl MenuKind {
    pub fn from_chip(kind: &ChipKind) -> Option<Self> {
        match kind {
            ChipKind::Todo => Some(Self::Todo),
            ChipKind::Priority => Some(Self::Priority),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Todo => "State",
            Self::Priority => "Priority",
        }
    }
}

struct Choice {
    value: Option<String>,
    label: String,
    colors: (Hsla, Hsla),
}

pub struct Menu {
    pub block: usize,
    pub kind: MenuKind,
    choices: Vec<Choice>,
    at: usize,
    focus: FocusHandle,
    current: Option<String>,
}

impl Menu {
    pub fn new(
        doc: &Document,
        block: usize,
        kind: MenuKind,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> Option<Self> {
        let BlockKind::Heading(h) = &doc.blocks.get(block)?.kind else {
            return None;
        };
        let (current, mut choices): (_, Vec<Choice>) = match kind {
            MenuKind::Todo => {
                let words = org_syntax::TodoKeywords::of(doc);
                let choices = words.open.iter().chain(&words.done).map(|w| Choice {
                    value: Some(w.clone()),
                    label: w.clone(),
                    colors: chips::todo(w, words.is_done(w)),
                });
                (h.keyword.clone(), choices.collect())
            }
            MenuKind::Priority => {
                let choices = ('A'..=org_syntax::lowest_priority(doc)).map(|p| Choice {
                    value: Some(p.to_string()),
                    label: p.to_string(),
                    colors: chips::priority(p),
                });
                (h.priority.map(String::from), choices.collect())
            }
        };
        choices.push(Choice {
            value: None,
            label: format!("No {}", kind.name().to_lowercase()),
            colors: (style::muted(), style::chip()),
        });
        let at = choices.iter().position(|c| c.value == current).unwrap_or(0);
        let focus = cx.focus_handle();
        let f = focus.clone();
        window.defer(cx, move |window, cx| window.focus(&f, cx));
        Some(Self {
            block,
            kind,
            choices,
            at,
            focus,
            current,
        })
    }

    pub fn value(&self, n: usize) -> Option<&str> {
        self.choices[n].value.as_deref()
    }

    pub fn overlay<V: MenuHost>(&self, at: Point<Pixels>, cx: &mut Context<V>) -> AnyElement {
        let mut list = div()
            .id("menu")
            .key_context("Menu")
            .track_focus(&self.focus)
            .on_action(cx.listener(|v, _: &Cancel, window, cx| v.close_menu(window, cx)))
            .on_action(cx.listener(|v, _: &Up, _, cx| move_in_menu(v, -1, cx)))
            .on_action(cx.listener(|v, _: &Down, _, cx| move_in_menu(v, 1, cx)))
            .on_action(cx.listener(|v, _: &Enter, window, cx| {
                if let Some(at) = v.menu().as_ref().map(|m| m.at) {
                    v.choose(at, window, cx);
                }
            }));
        for (n, c) in self.choices.iter().enumerate() {
            let row = ui_kit::menu::choice(
                c.label.clone().into(),
                c.colors,
                c.value == self.current,
                n == self.at,
                style::chip(),
            );
            list = list.child(row.on_click(cx.listener(move |v, _, w, cx| v.choose(n, w, cx))));
        }
        let colors = ui_kit::menu::Colors {
            paper: style::paper(),
            ink: style::ink(),
            edge: style::faint(),
            font: style::SANS,
        };
        ui_kit::menu::popover(list, at, self.kind.name(), colors)
    }
}

pub(crate) trait MenuHost: Sized + 'static {
    fn menu(&mut self) -> &mut Option<Menu>;
    fn choose(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>);
    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

fn move_in_menu<V: MenuHost>(view: &mut V, by: isize, cx: &mut Context<V>) {
    if let Some(m) = view.menu().as_mut() {
        m.at = (m.at as isize + by).rem_euclid(m.choices.len() as isize) as usize;
        cx.notify();
    }
}

impl PageView {
    pub(crate) fn open_menu(
        &mut self,
        block: usize,
        kind: MenuKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(h) = self.editor.heading_of(block) else {
            return;
        };
        self.menu = Menu::new(&self.editor.doc, h, kind, window, cx);
        cx.notify();
    }

    pub(crate) fn menu_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let m = self.menu.as_ref()?;
        let b = self.layout.block(m.block)?;
        let below = match b
            .chips
            .iter()
            .find(|c| MenuKind::from_chip(&c.kind) == Some(m.kind))
        {
            Some(c) => point(c.bounds.left(), c.bounds.bottom() + px(4.)),
            None => point(b.style.indent, b.style.line_height + px(4.)),
        };
        Some(m.overlay(self.to_window(below + point(px(0.), b.top)), cx))
    }
}

impl MenuHost for PageView {
    fn menu(&mut self) -> &mut Option<Menu> {
        &mut self.menu
    }

    fn choose(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else { return };
        let value = menu.value(n);
        match menu.kind {
            MenuKind::Todo => {
                let now = chrono::Local::now().naive_local();
                self.edit(cx, |e| {
                    e.set_todo(menu.block, value.map(str::to_owned), now)
                });
            }
            MenuKind::Priority => {
                self.edit(cx, |e| {
                    e.set_priority(menu.block, value.and_then(|v| v.chars().next()))
                });
            }
        }
        window.focus(&self.focus, cx);
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }
}
