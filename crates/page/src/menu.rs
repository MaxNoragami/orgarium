//! A heading's state and priority menus: a vertical list under the chip,
//! with the current choice ticked and "None" at the end. Clicks, arrows,
//! Enter and Escape; nothing changes until a choice is made.
use crate::chips::{self, ChipKind};
use crate::view::PageView;
use crate::{Cancel, style};
use gpui::{
    AnyElement, Context, FocusHandle, Hsla, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, anchored, deferred, div, point,
    prelude::FluentBuilder, px,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    Todo,
    Priority,
}

/// One choice: what it sets (`None` removes) and how its chip looks.
pub struct Choice {
    pub value: Option<String>,
    pub label: String,
    pub colors: (Hsla, Hsla),
    pub group: &'static str,
}

pub struct Menu {
    pub block: usize,
    pub kind: MenuKind,
    pub choices: Vec<Choice>,
    /// The choice the keyboard is on.
    pub at: usize,
    pub current: Option<String>,
    focus: FocusHandle,
}

impl PageView {
    /// Open the state or priority menu of the heading at `block`.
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
        let heading = self.editor.heading(h);
        let (current, mut choices) = match kind {
            MenuKind::Todo => {
                let k = folio_org::TodoKeywords::of(&self.editor.doc);
                let open = k.open.iter().map(|w| (w, false, "To do"));
                let done = k.done.iter().map(|w| (w, true, "Done"));
                let choices: Vec<Choice> = open
                    .chain(done)
                    .map(|(w, is_done, group)| Choice {
                        value: Some(w.clone()),
                        label: w.clone(),
                        colors: chips::todo(w, is_done),
                        group,
                    })
                    .collect();
                (heading.and_then(|x| x.keyword.clone()), choices)
            }
            MenuKind::Priority => {
                let choices = self
                    .editor
                    .priorities()
                    .into_iter()
                    .map(|p| Choice {
                        value: Some(p.to_string()),
                        label: p.to_string(),
                        colors: chips::priority(p),
                        group: "Priority",
                    })
                    .collect();
                (heading.and_then(|x| x.priority).map(String::from), choices)
            }
        };
        choices.push(Choice {
            value: None,
            label: match kind {
                MenuKind::Todo => "No state".into(),
                MenuKind::Priority => "No priority".into(),
            },
            colors: (style::muted(), style::paper()),
            group: "",
        });
        let at = choices.iter().position(|c| c.value == current).unwrap_or(0);
        let focus = cx.focus_handle();
        let f = focus.clone();
        window.defer(cx, move |window, cx| window.focus(&f, cx));
        self.menu = Some(Menu {
            block: h,
            kind,
            choices,
            at,
            current,
            focus,
        });
        cx.notify();
    }

    /// Set the choice `n` of the open menu and close it.
    pub(crate) fn choose(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else { return };
        let Some(choice) = menu.choices.get(n) else {
            return;
        };
        let now = chrono::Local::now().naive_local();
        let value = choice.value.clone();
        match menu.kind {
            MenuKind::Todo => self.edit(cx, |e| e.set_todo(menu.block, value, now)),
            MenuKind::Priority => {
                let p = value.and_then(|v| v.chars().next());
                self.edit(cx, |e| e.set_priority(menu.block, p))
            }
        }
        window.focus(&self.focus, cx);
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn move_in_menu(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(m) = self.menu.as_mut() {
            let n = m.choices.len() as isize;
            m.at = (m.at as isize + by).rem_euclid(n) as usize;
            cx.notify();
        }
    }

    pub(crate) fn menu_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let m = self.menu.as_ref()?;
        let b = self.layout.block(m.block)?;
        let want = match m.kind {
            MenuKind::Todo => ChipKind::Todo,
            MenuKind::Priority => ChipKind::Priority,
        };
        // Under its chip, or under the line's start when the heading had
        // none yet.
        let below = match b.chips.iter().find(|c| c.kind == want) {
            Some(c) => point(c.bounds.left(), c.bounds.bottom() + px(4.)),
            None => point(b.style.indent, b.style.line_height + px(4.)),
        };
        let at = self.to_window(below + point(px(0.), b.top));
        let mut list = div()
            .id("menu")
            .key_context("FolioMenu")
            .track_focus(&m.focus)
            .role(Role::Menu)
            .aria_label(match m.kind {
                MenuKind::Todo => "State",
                MenuKind::Priority => "Priority",
            })
            .on_action(cx.listener(|v, _: &Cancel, window, cx| v.close_menu(window, cx)))
            .on_action(cx.listener(|v, _: &crate::Up, _, cx| v.move_in_menu(-1, cx)))
            .on_action(cx.listener(|v, _: &crate::Down, _, cx| v.move_in_menu(1, cx)))
            .on_action(cx.listener(|v, _: &crate::Enter, window, cx| {
                let at = v.menu.as_ref().map_or(0, |m| m.at);
                v.choose(at, window, cx)
            }))
            .min_w(px(168.))
            .p_1()
            .flex()
            .flex_col()
            .bg(style::paper())
            .border_1()
            .border_color(style::faint())
            .rounded(px(8.))
            .shadow_lg()
            .font_family(style::SANS)
            .text_size(px(13.))
            .text_color(style::ink());
        let mut group = "";
        for (n, c) in m.choices.iter().enumerate() {
            if c.group != group && !c.group.is_empty() {
                group = c.group;
                list = list.child(
                    div()
                        .px_2()
                        .pt_1()
                        .text_size(px(11.))
                        .text_color(style::muted())
                        .child(group),
                );
            } else if c.group.is_empty() {
                list = list.child(div().my_1().h(px(1.)).bg(style::chip()));
            }
            let on = c.value == m.current;
            let label: SharedString = c.label.clone().into();
            let pill = div()
                .px(px(7.))
                .py(px(1.))
                .rounded(px(5.))
                .text_size(px(12.))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(c.colors.0)
                .bg(c.colors.1)
                .child(label.clone());
            let id = SharedString::from(format!("menu-{}", c.label));
            let row = div()
                .id(id.clone())
                .debug_selector(|| id.to_string())
                .role(Role::MenuItemRadio)
                .aria_label(label)
                .px_2()
                .py(px(5.))
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .rounded(px(5.))
                .cursor_pointer()
                .when(n == m.at, |d| d.bg(style::chip()))
                .hover(|d| d.bg(style::chip()))
                .child(pill)
                .child(
                    div()
                        .text_color(style::accent())
                        .child(if on { "✓" } else { "" }),
                )
                .on_click(cx.listener(move |v, _, window, cx| v.choose(n, window, cx)));
            list = list.child(row);
        }
        Some(
            deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(list.occlude()),
            )
            .into_any_element(),
        )
    }
}
