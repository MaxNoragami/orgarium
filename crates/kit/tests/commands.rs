//! A menu of commands: the keys point past those that cannot be picked, Enter picks, and Escape closes.
use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, TestAppContext,
    Window, div, hsla, point, px, size,
};
use ui_kit::Palette;
use ui_kit::menu::{Commands, MenuEvent};

fn palette() -> Palette {
    let grey = hsla(0., 0., 0.5, 1.);
    Palette {
        ink: hsla(0., 0., 0.1, 1.),
        muted: grey,
        faint: grey,
        accent: hsla(0.05, 0.6, 0.4, 1.),
        paper: hsla(0., 0., 1., 1.),
        edge: hsla(0., 0., 0.85, 1.),
        ring: hsla(0.05, 0.6, 0.4, 1.),
        on_accent: hsla(0., 0., 1., 1.),
        hover: hsla(0., 0., 0.94, 1.),
        range: grey,
        chosen: (hsla(0.05, 0.55, 0.32, 1.), hsla(0.05, 0.6, 0.93, 1.)),
        font: "Noto Sans",
    }
}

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
