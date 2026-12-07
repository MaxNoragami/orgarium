//! A menu of commands: the keys point past those that cannot be picked, Enter picks, and Escape closes.
mod support;
use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext,
    Window, div, point, px, size,
};
use support::palette;
use ui_kit::menu::{Commands, MenuEvent};

struct Harness {
    menu: Entity<Commands>,
    events: Vec<MenuEvent>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.menu.clone())
    }
}

#[gpui::test]
fn the_keys_skip_what_cannot_be_picked_enter_picks_and_escape_closes(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_base::init(cx);
        ui_kit::bind_keys(cx);
    });
    let (h, cx) = cx.add_window_view(|window, cx| {
        let items = vec![
            ("Open".into(), true),
            ("Gone".into(), false),
            ("Remove".into(), true),
        ];
        let menu = cx.new(|cx| {
            Commands::new(
                "Note",
                items,
                point(px(10.), px(10.)),
                palette(),
                window,
                cx,
            )
        });
        cx.subscribe(&menu, |h: &mut Harness, _, e: &MenuEvent, _| {
            h.events.push(e.clone())
        })
        .detach();
        Harness {
            menu,
            events: Vec::new(),
        }
    });
    cx.simulate_resize(size(px(400.), px(300.)));
    cx.run_until_parked();
    cx.simulate_keystrokes("down down enter");
    cx.simulate_keystrokes("up enter escape");
    let events = h.read_with(cx, |h, _| h.events.clone());
    assert_eq!(
        events,
        [
            MenuEvent::Picked(2),
            MenuEvent::Picked(0),
            MenuEvent::Closed
        ],
        "Down skips Gone, and Up from Remove skips it back to Open"
    );
}
