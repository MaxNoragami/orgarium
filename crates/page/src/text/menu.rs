//! Heading chips open the same menus as the old page.
use super::view::TextPage;
use crate::menu::{Menu, MenuHost, MenuKind};
use gpui::{AnyElement, Context, Pixels, Point, Window, point, px};
use org_model::Moment;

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
        self.menu = Menu::new(self.editor.note.doc(), i, kind, window, cx);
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

impl MenuHost for TextPage {
    fn menu(&mut self) -> &mut Option<Menu> {
        &mut self.menu
    }

    fn choose(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else { return };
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

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }
}
