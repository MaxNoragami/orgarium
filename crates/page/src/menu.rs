//! The state and priority menus that heading chips open.
use crate::chips::{self, ChipKind};
use crate::view::TextPage;
use crate::{Cancel, Down, Enter, Up, style};
use gpui::{
    AnyElement, Context, FocusHandle, Hsla, InteractiveElement, ParentElement, Pixels, Point,
    Window, div, point, px,
};
use org_model::{BlockKind, Document, Moment};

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
    /// The note's revision when the menu opened; `block` counts blocks of that text.
    revision: u64,
}

impl Menu {
    pub fn new(
        (doc, revision): (&Document, u64),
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
                let range = org_syntax::priorities(doc);
                let choices = (range.highest..=range.lowest).map(|p| Choice {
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
            revision,
        })
    }

    pub fn value(&self, n: usize) -> Option<&str> {
        self.choices[n].value.as_deref()
    }

    pub fn overlay(&self, at: Point<Pixels>, cx: &mut Context<TextPage>) -> AnyElement {
        let mut list = div()
            .id("menu")
            .key_context("Menu")
            .track_focus(&self.focus)
            .on_action(cx.listener(|v, _: &Cancel, window, cx| v.close_menu(window, cx)))
            .on_action(cx.listener(|v, _: &Up, _, cx| v.move_in_menu(-1, cx)))
            .on_action(cx.listener(|v, _: &Down, _, cx| v.move_in_menu(1, cx)))
            .on_action(cx.listener(|v, _: &Enter, window, cx| {
                if let Some(at) = v.menu.as_ref().map(|m| m.at) {
                    v.choose(at, window, cx);
                }
            }));
        for (n, c) in self.choices.iter().enumerate() {
            let row = ui_kit::menu::choice(
                c.label.clone().into(),
                c.colors,
                c.value == self.current,
                n == self.at,
                style::palette(),
            );
            list = list.child(row.on_click(cx.listener(move |v, _, w, cx| v.choose(n, w, cx))));
        }
        ui_kit::menu::popover(list, at, self.kind.name(), style::palette())
    }
}

impl TextPage {
    pub(crate) fn menu_press(
        &mut self,
        p: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.menu.is_some() {
            self.close_menu(window, cx);
            return true;
        }
        let p = self.to_page(p);
        let hit = self.layout.blocks.iter().enumerate().find_map(|(i, b)| {
            let local = p - point(px(0.), b.top);
            b.chips
                .iter()
                .find_map(|c| {
                    c.bounds
                        .contains(&local)
                        .then(|| MenuKind::from_chip(&c.kind))
                        .flatten()
                })
                .map(|kind| (i, kind))
        });
        let Some((i, kind)) = hit else { return false };
        self.menu = Menu::new(
            (self.editor.note.doc(), self.editor.note.revision()),
            i,
            kind,
            window,
            cx,
        );
        cx.notify();
        true
    }

    pub(crate) fn menu_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let m = self.menu.as_ref()?;
        let b = self.layout.blocks.get(m.block)?;
        let chip = b
            .chips
            .iter()
            .find(|c| MenuKind::from_chip(&c.kind) == Some(m.kind))?;
        let at = self.to_window(point(
            chip.bounds.left(),
            b.top + chip.bounds.bottom() + px(4.),
        ));
        Some(m.overlay(at, cx))
    }
}

impl TextPage {
    fn move_in_menu(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(m) = self.menu.as_mut() {
            m.at = (m.at as isize + by).rem_euclid(m.choices.len() as isize) as usize;
            cx.notify();
        }
    }

    fn choose(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else { return };
        if menu.revision != self.editor.note.revision() {
            return self.close_menu(window, cx);
        }
        let value = menu.value(n);
        match menu.kind {
            MenuKind::Todo => {
                let now = chrono::Local::now().naive_local();
                let now = Moment {
                    date: now.date(),
                    time: Some(now.time()),
                    until: None,
                };
                self.edit(cx, |e| e.set_todo(menu.block, value, now));
            }
            MenuKind::Priority => {
                self.edit(cx, |e| {
                    e.set_priority(menu.block, value.and_then(|v| v.chars().next()))
                });
            }
        }
        window.focus(&self.focus, cx);
    }

    pub(crate) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }
}
