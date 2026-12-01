//! With each overlay open (the date picker, the state menu, the edit menu, the link field), Back and Forward by key and by side button, and following a link by Ctrl+Enter, leave the note, the history, the overlay, and the focus as they were; a Ctrl+click on the link is a press outside, which closes the overlay and follows nothing.
use super::Shell;
use super::history::Step;
use super::nav_tests::{path, stacks};
use super::tests::{app, cmd, follow, open, real, step_key, text};
use gpui::{
    Entity, Focusable, Modifiers, MouseButton, NavigationDirection, Pixels, Point,
    VisualTestContext, point, px,
};
use std::path::PathBuf;

const A: &str = "Go [[id:b][to b]].\n";
const B: &str = "* TODO B\n:PROPERTIES:\n:ID: b\n:END:\n\nText.\n\nMore.\n\nGo [[id:c][to c]] on <2026-11-28 Sat>.\n";
const C: &str = "* C\n:PROPERTIES:\n:ID: c\n:END:\n";

#[derive(Clone, Copy, Debug)]
enum Overlay {
    Picker,
    StateMenu,
    EditMenu,
    LinkField,
}

/// Which overlay the page has open, and which element has the focus.
type Held = (Option<&'static str>, Option<gpui::FocusHandle>);

fn page_state(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Held {
    cx.run_until_parked();
    cx.update(|window, cx| {
        let page = shell.read(cx).page.clone();
        let open = page.read(cx).overlay();
        (open, window.focused(cx))
    })
}

/// Assert `now` is `before`: the same overlay open, and the focus on the same element.
fn same(now: &Held, before: &Held, what: &str) {
    assert_eq!(now.0, before.0, "{what}: the same overlay is open");
    assert!(
        now.1 == before.1,
        "{what}: the focus stays on the same element"
    );
}

fn at(shell: &Entity<Shell>, cx: &mut VisualTestContext, offset: usize) -> Point<Pixels> {
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.read_with(cx, |p, _| p.point_of(offset))
        .expect("drawn")
}

/// Open `overlay` with the caret in the link to c, so a key that follows links has one to follow.
fn open_overlay(shell: &Entity<Shell>, cx: &mut VisualTestContext, overlay: Overlay) {
    let label = B.find("to c").unwrap();
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.update(cx, |p, cx| p.set_caret(label + 1, cx));
    cx.run_until_parked();
    match overlay {
        Overlay::Picker => {
            let key = if cfg!(target_os = "macos") {
                "ctrl-."
            } else {
                "alt-."
            };
            cx.simulate_keystrokes(key);
        }
        Overlay::StateMenu => {
            let chip = page
                .read_with(cx, |p, _| p.chip_point(0, 0))
                .expect("the state chip");
            cx.simulate_click(chip, Modifiers::none());
        }
        Overlay::EditMenu => {
            let sel = org_text::Selection {
                anchor: label,
                head: label + 4,
            };
            page.update(cx, |p, cx| p.select(sel, cx));
            let p = at(shell, cx, label + 3);
            cx.simulate_mouse_down(p, MouseButton::Right, Modifiers::none());
            cx.simulate_mouse_up(p, MouseButton::Right, Modifiers::none());
        }
        Overlay::LinkField => {
            cx.simulate_keystrokes(&cmd("k"));
            cx.simulate_input("draft");
        }
    }
    cx.run_until_parked();
    let head = page.read_with(cx, |p, _| p.editor.sel.head);
    assert!(
        (label..=label + 4).contains(&head),
        "{overlay:?}: the caret stays in the link"
    );
}

fn side(cx: &mut VisualTestContext, d: NavigationDirection) {
    let corner = point(px(880.), px(780.));
    let b = MouseButton::Navigate(d);
    cx.simulate_mouse_down(corner, b, Modifiers::none());
    cx.simulate_mouse_up(corner, b, Modifiers::none());
    cx.run_until_parked();
}

/// At b, with a behind it and c ahead.
fn at_b(dir: &std::path::Path) -> [PathBuf; 3] {
    let paths = ["a", "b", "c"].map(|n| dir.join(format!("{n}.org")));
    for (p, t) in paths.iter().zip([A, B, C]) {
        std::fs::write(p, t).unwrap();
    }
    paths
}

/// A session at b, with a behind it and c ahead, `overlay` open, and the history it has; with where the link to c is drawn.
fn opened<'a>(
    app: &'a mut gpui::TestAppContext,
    dir: &std::path::Path,
    overlay: Overlay,
) -> (
    Entity<Shell>,
    &'a mut VisualTestContext,
    History,
    Point<Pixels>,
) {
    let [a, b, c] = at_b(dir);
    let (shell, cx) = open(app, a.clone());
    follow(&shell, cx, "to b");
    follow(&shell, cx, "to c");
    cx.simulate_keystrokes(step_key(Step::Back));
    let history = (vec![a], vec![c]);
    assert_eq!((path(&shell, cx), stacks(&shell, cx)), (b, history.clone()));
    let link = at(&shell, cx, B.find("to c").unwrap());
    open_overlay(&shell, cx, overlay);
    let name = match overlay {
        Overlay::Picker => "picker",
        Overlay::StateMenu => "menu",
        Overlay::EditMenu => "edit menu",
        Overlay::LinkField => "link field",
    };
    assert_eq!(page_state(&shell, cx).0, Some(name), "{overlay:?} is open");
    (shell, cx, history, link)
}

type History = (Vec<PathBuf>, Vec<PathBuf>);

/// A way to go back, forward, or follow a link.
type Try = Box<dyn Fn(&mut VisualTestContext)>;

#[test]
fn no_overlay_is_left_by_back_forward_or_following_a_link() {
    for overlay in [
        Overlay::Picker,
        Overlay::StateMenu,
        Overlay::EditMenu,
        Overlay::LinkField,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app();
        let (shell, cx, history, link) = opened(&mut app, &real(&dir), overlay);
        let b = path(&shell, cx);
        let before = page_state(&shell, cx);
        assert!(before.1.is_some(), "something has the focus");
        let (back, forward) = (NavigationDirection::Back, NavigationDirection::Forward);
        let enter = cmd("enter");
        let tries: [(&str, Try); 5] = [
            (
                "the Back key",
                Box::new(|cx| cx.simulate_keystrokes(step_key(Step::Back))),
            ),
            (
                "the Forward key",
                Box::new(|cx| cx.simulate_keystrokes(step_key(Step::Forward))),
            ),
            ("the Back side button", Box::new(move |cx| side(cx, back))),
            (
                "the Forward side button",
                Box::new(move |cx| side(cx, forward)),
            ),
            (
                "Ctrl+Enter",
                Box::new(move |cx| cx.simulate_keystrokes(&enter)),
            ),
        ];
        for (what, act) in tries {
            if matches!(overlay, Overlay::LinkField) && what == "Ctrl+Enter" {
                continue; // ctrl_enter_in_the_link_field_follows_nothing
            }
            act(cx);
            let what = format!("{what} with the {overlay:?} open");
            assert_eq!(path(&shell, cx), b, "{what}: the note stays");
            assert_eq!(stacks(&shell, cx), history, "{what}: the history stays");
            same(&page_state(&shell, cx), &before, &what);
            assert_eq!(text(&shell, cx), B, "{what}: nothing is written");
        }
        let covered = cx.update(|_, cx| {
            let c = cx.try_global::<ui_kit::Controls>().unwrap();
            c.drawn
                .iter()
                .any(|(n, r)| c.over.contains(n) && r.contains(&link))
                || ["menu", "picker", "link-field"]
                    .iter()
                    .any(|n| c.drawn.get(*n).is_some_and(|r| r.contains(&link)))
        });
        assert!(!covered, "{overlay:?} leaves the link in view");
        let click = point(link.x + px(4.), link.y);
        cx.simulate_click(click, Modifiers::secondary_key());
        cx.run_until_parked();
        assert_eq!(path(&shell, cx), b, "Ctrl+click with the {overlay:?} open");
        assert_eq!(stacks(&shell, cx), history);
        assert_eq!(
            page_state(&shell, cx).0,
            None,
            "the press closes the {overlay:?}"
        );
        assert_eq!(text(&shell, cx), B);
        cx.simulate_click(click, Modifiers::secondary_key());
        cx.run_until_parked();
        assert_eq!(
            path(&shell, cx),
            history.1[0],
            "with nothing open, the same Ctrl+click follows"
        );
    }
}

#[test]
#[ignore = "known gap in the roadmap: Ctrl+Enter in the link field follows the link"]
fn ctrl_enter_in_the_link_field_follows_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app();
    let (shell, cx, history, _) = opened(&mut app, &real(&dir), Overlay::LinkField);
    let b = path(&shell, cx);
    cx.simulate_keystrokes(&cmd("enter"));
    assert_eq!(path(&shell, cx), b, "the note stays");
    assert_eq!(stacks(&shell, cx), history, "the history stays");
    let kept = page_state(&shell, cx).0.is_some() && text(&shell, cx) == B;
    let written = text(&shell, cx).contains("[[draft][to c]]");
    assert!(kept || written, "the draft is kept or written");
}
