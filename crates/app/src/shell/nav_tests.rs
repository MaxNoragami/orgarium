use super::header::{Control, step_keys};
use super::history::{Screen, Step};
use super::report_tests::alerted;
use super::tests::{app, caret, follow, open, real, step_key};
use gpui::{
    Bounds, Entity, Modifiers, MouseButton, NavigationDirection, Pixels, VisualTestContext,
};
use std::{fs, path::Path, path::PathBuf};
use ui_kit::Controls;

pub(super) const A: &str = "Go [[id:b][to b]].\n";
pub(super) const B: &str =
    "* B\n:PROPERTIES:\n:ID: b\n:END:\nGo [[id:c][to c]] or [[id:d][to d]].\n";
pub(super) const C: &str = "Text\n* C\n:PROPERTIES:\n:ID: c\n:END:\n";
pub(super) const D: &str = "* D\n:PROPERTIES:\n:ID: d\n:END:\n";

/// Notes a to d in `dir`: a links to b, and b to c and d.
pub(super) fn chain(dir: &Path) -> [PathBuf; 4] {
    let names = ["a", "b", "c", "d"];
    let texts = [A, B, C, D];
    names.map(|n| {
        let p = dir.join(format!("{n}.org"));
        let i = names.iter().position(|x| *x == n).unwrap();
        fs::write(&p, texts[i]).unwrap();
        p
    })
}

pub(super) fn path(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> PathBuf {
    shell.read_with(cx, |s, _| s.path.as_path().to_path_buf())
}

/// The notes behind and ahead, by path.
pub(super) fn stacks(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let paths = |v: Vec<&Screen>| {
        v.into_iter()
            .map(|s| match s {
                Screen::Note(v) => v.path.as_path().to_path_buf(),
                Screen::Dashboard => PathBuf::from("dashboard"),
                Screen::Notebook(l) => l.tab.root().unwrap().to_path_buf(),
            })
            .collect()
    };
    let _ = shell;
    super::tests::frame(cx).read_with(cx, |f, _| {
        let (back, forward) = f.history.stacks();
        (paths(back), paths(forward))
    })
}

fn enabled(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (bool, bool) {
    let _ = shell;
    super::tests::frame(cx).read_with(cx, |f, _| {
        (f.enabled(Control::Back), f.enabled(Control::Forward))
    })
}

pub(super) fn bounds(cx: &mut VisualTestContext, name: &str) -> Bounds<Pixels> {
    cx.update(|_, cx| Controls::get(cx, name)).expect(name)
}

pub(super) fn press(cx: &mut VisualTestContext, name: &str) {
    let at = bounds(cx, name).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

use super::Shell;

/// Ways to step: the keys, the mouse's side buttons over the page, and the header's buttons.
#[derive(Clone, Copy, Debug)]
enum Way {
    Keys,
    SideButtons,
    HeaderButtons,
}

/// Take one step `step` the `way` given.
fn take(cx: &mut VisualTestContext, way: Way, step: Step) {
    match way {
        Way::Keys => cx.simulate_keystrokes(step_key(step)),
        Way::SideButtons => {
            let on_page = gpui::point(gpui::px(400.), gpui::px(300.));
            let d = match step {
                Step::Back => NavigationDirection::Back,
                Step::Forward => NavigationDirection::Forward,
            };
            cx.simulate_mouse_down(on_page, MouseButton::Navigate(d), Modifiers::none());
            cx.simulate_mouse_up(on_page, MouseButton::Navigate(d), Modifiers::none());
            cx.run_until_parked();
        }
        Way::HeaderButtons => match step {
            Step::Back => press(cx, "back"),
            Step::Forward => press(cx, "forward"),
        },
    }
}

#[test]
fn back_and_forward_walk_both_stacks_one_step_each_and_put_the_caret_back() {
    for way in [Way::Keys, Way::SideButtons, Way::HeaderButtons] {
        let dir = tempfile::tempdir().unwrap();
        let [a, b, c, _] = chain(&real(&dir));
        let mut app = app();
        let (shell, cx) = open(&mut app, a.clone());
        assert_eq!(enabled(&shell, cx), (false, false));
        take(cx, way, Step::Back);
        assert_eq!(path(&shell, cx), a, "{way:?}: nothing to step to");
        let in_a = follow(&shell, cx, "to b");
        let in_b = follow(&shell, cx, "to c");
        let in_c = C.find("* C").unwrap();
        assert_eq!((path(&shell, cx), caret(&shell, cx)), (c.clone(), in_c));
        assert_eq!(stacks(&shell, cx), (vec![a.clone(), b.clone()], vec![]));
        assert_eq!(enabled(&shell, cx), (true, false));

        let walk = [
            (Step::Back, &b, in_b, (true, true)),
            (Step::Back, &a, in_a, (false, true)),
            (Step::Back, &a, in_a, (false, true)),
            (Step::Forward, &b, in_b, (true, true)),
            (Step::Forward, &c, in_c, (true, false)),
            (Step::Forward, &c, in_c, (true, false)),
        ];
        for (step, to, at, buttons) in walk {
            take(cx, way, step);
            let here = (path(&shell, cx), caret(&shell, cx));
            assert_eq!(here, (to.clone(), at), "{way:?}: one {step:?}, one step");
            assert_eq!(enabled(&shell, cx), buttons, "{way:?}");
        }
        assert_eq!(stacks(&shell, cx), (vec![a, b], vec![]));
    }
}

#[test]
fn a_note_gone_from_the_history_shows_why_and_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let [a, b, c, _] = chain(&real(&dir));
    let mut app = app();
    let (shell, cx) = open(&mut app, a.clone());
    let in_a = follow(&shell, cx, "to b");
    follow(&shell, cx, "to c");
    let in_c = caret(&shell, cx);
    fs::remove_file(&b).unwrap();
    cx.simulate_keystrokes(step_key(Step::Back));
    assert_eq!((path(&shell, cx), caret(&shell, cx)), (c.clone(), in_c));
    assert!(alerted(cx).is_some(), "the failure shows");
    assert_eq!(stacks(&shell, cx), (vec![a.clone()], vec![]));
    cx.simulate_keystrokes(step_key(Step::Back));
    assert_eq!((path(&shell, cx), caret(&shell, cx)), (a.clone(), in_a));
    assert_eq!(alerted(cx), None);
    assert_eq!(stacks(&shell, cx), (vec![], vec![c.clone()]));
    cx.simulate_keystrokes(step_key(Step::Forward));
    assert_eq!(path(&shell, cx), c);
}

/// Close the folder `dir` to the user, or open it again; false where closing it changes nothing.
#[cfg(unix)]
fn close(dir: &Path, closed: bool) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let mode = if closed { 0o000 } else { 0o755 };
    fs::set_permissions(dir, fs::Permissions::from_mode(mode)).unwrap();
    !closed || fs::read_dir(dir).is_err()
}

#[cfg(not(unix))]
fn close(_: &Path, _: bool) -> bool {
    false
}

#[test]
fn a_note_that_cannot_be_read_stays_in_the_history() {
    for closed_folder in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = real(&dir);
        fs::create_dir(root.join(".git")).unwrap();
        let sub = root.join("sub");
        fs::create_dir(&sub).unwrap();
        let (a, b) = (sub.join("a.org"), root.join("b.org"));
        fs::write(&a, A).unwrap();
        fs::write(&b, B).unwrap();
        let mut app = app();
        let (shell, cx) = open(&mut app, a.clone());
        follow(&shell, cx, "to b");
        assert_eq!(path(&shell, cx), b);
        if !closed_folder {
            fs::write(&a, [0xff, 0xfe]).unwrap();
        } else if !close(&sub, true) {
            close(&sub, false);
            testkit::skipped("a closed folder", "this user or OS reads through it");
            continue;
        }
        cx.simulate_keystrokes(step_key(Step::Back));
        close(&sub, false);
        let what = if closed_folder {
            "closed folder"
        } else {
            "bad text"
        };
        assert_eq!(path(&shell, cx), b, "{what}");
        assert!(alerted(cx).is_some(), "{what}: the failure shows");
        let visit = (vec![a.clone()], vec![]);
        assert_eq!(stacks(&shell, cx), visit, "{what}: the visit stays");
        fs::write(&a, A).unwrap();
        cx.simulate_keystrokes(step_key(Step::Back));
        assert_eq!(path(&shell, cx), a, "{what}");
    }
}

/// WCAG contrast of two opaque colors.
fn contrast(a: gpui::Hsla, b: gpui::Hsla) -> f32 {
    let lin = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = |c: gpui::Hsla| {
        let c = gpui::Rgba::from(c);
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Press and release `name`: a button clicks on the release.
pub(super) fn key(cx: &mut VisualTestContext, name: &str) {
    let keystroke = gpui::Keystroke::parse(name).unwrap();
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
    cx.run_until_parked();
}

pub(super) fn focused(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<Control> {
    let _ = shell;
    let frame = super::tests::frame(cx);
    cx.update(|window, cx| {
        let f = frame.read(cx);
        Control::ALL
            .into_iter()
            .find(|c| f.focus_of(*c).is_focused(window))
    })
}

#[test]
fn f6_reaches_the_header_whose_buttons_show_a_ring_and_work_from_the_keys() {
    let dir = tempfile::tempdir().unwrap();
    let [a, b, c, _] = chain(&real(&dir));
    let mut app = app();
    let (shell, cx) = open(&mut app, a.clone());
    cx.simulate_keystrokes("f6");
    let first = Some(Control::Drawer);
    assert_eq!(focused(&shell, cx), first, "the sidebar first");
    cx.simulate_keystrokes("tab");
    let next = Some(Control::Minimize);
    assert_eq!(focused(&shell, cx), next, "skips disabled buttons");
    cx.simulate_keystrokes("shift-tab shift-tab");
    assert_eq!(focused(&shell, cx), Some(Control::Close), "wraps around");
    cx.simulate_keystrokes("escape");
    assert_eq!(focused(&shell, cx), None);
    follow(&shell, cx, "to b");
    cx.simulate_keystrokes("f6 tab");
    assert_eq!(focused(&shell, cx), Some(Control::Back));
    let ring = cx.update(|_, cx| {
        (cx.global::<Controls>().marks.iter().rev())
            .find(|(name, mark)| name.as_ref() == "back" && mark.ring)
            .map(|(_, mark)| (mark.color, mark.ground))
    });
    let (color, ground) = ring.expect("a focus ring on Back");
    assert!(contrast(color, ground) >= 3., "the ring has 3:1");
    key(cx, "enter");
    assert_eq!(path(&shell, cx), a);
    assert!(
        page_focused(&shell, cx),
        "a step puts the focus on the page"
    );
    cx.simulate_keystrokes("f6 tab");
    let past = Some(Control::Forward);
    assert_eq!(focused(&shell, cx), past, "past Back, which does nothing");
    key(cx, "space");
    assert_eq!(path(&shell, cx), b);
    cx.simulate_keystrokes("f6 f6");
    assert_eq!(focused(&shell, cx), None, "F6 again goes back to the page");

    // The note behind goes: Back stays, and the focus moves on from the button that went disabled.
    follow(&shell, cx, "to c");
    cx.simulate_keystrokes(step_key(Step::Back));
    fs::remove_file(&a).unwrap();
    cx.simulate_keystrokes("f6 tab");
    assert_eq!(focused(&shell, cx), Some(Control::Back));
    key(cx, "enter");
    assert_eq!(path(&shell, cx), b, "a is gone");
    assert_eq!(enabled(&shell, cx), (false, true));
    assert_eq!(focused(&shell, cx), Some(Control::Forward));
    key(cx, "enter");
    assert_eq!(path(&shell, cx), c);
}

fn page_focused(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        let page = shell.read(cx).page.clone();
        gpui::Focusable::focus_handle(page.read(cx), cx).is_focused(window)
    })
}

#[test]
fn the_step_keys_and_f6_mean_nothing_to_the_page() {
    for mac in [false, true] {
        let app = app();
        app.update(|cx| {
            note_page::bind_keys_for(cx, mac);
            for key in step_keys(mac).into_iter().chain(["f6"]) {
                let input = gpui::Keystroke::parse(key).unwrap();
                let taken = cx.all_bindings_for_input(&[input]);
                assert!(taken.is_empty(), "the page binds {key} (mac: {mac})");
            }
        });
    }
}

#[test]
fn a_link_to_where_the_caret_is_changes_no_history() {
    let dir = tempfile::tempdir().unwrap();
    let [_, b, _, _] = chain(&real(&dir));
    let s = real(&dir).join("s.org");
    let own =
        "[[file:s.org][me]] [[id:h][head]] [[id:b][to b]].\n* H\n:PROPERTIES:\n:ID: h\n:END:\n";
    fs::write(&s, own).unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, s.clone());
    follow(&shell, cx, "to b");
    cx.simulate_keystrokes(step_key(Step::Back));
    assert_eq!(stacks(&shell, cx), (vec![], vec![b.clone()]));
    let again = own.replace("me]]", "me again]]");
    fs::write(&s, &again).unwrap();
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.update(cx, |p, cx| p.set_caret(0, cx));
    cx.simulate_keystrokes(&super::tests::cmd("enter"));
    assert_eq!(
        super::tests::text(&shell, cx),
        again,
        "the link was followed"
    );
    assert_eq!(caret(&shell, cx), 0);
    assert_eq!(
        stacks(&shell, cx),
        (vec![], vec![b]),
        "same note, same caret"
    );
    follow(&shell, cx, "head");
    assert_eq!(caret(&shell, cx), again.find("* H").unwrap());
    assert_eq!(
        stacks(&shell, cx),
        (vec![s.clone()], vec![]),
        "another caret is a visit"
    );
    cx.simulate_keystrokes(step_key(Step::Back));
    assert_eq!(path(&shell, cx), s);
}
