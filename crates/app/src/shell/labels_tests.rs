//! Labels against icons, over every button a session draws: the header, the link bar and field, the date picker's views and type list, and the state, priority, and edit menus.
use super::Shell;
use super::tests::{app, cmd, open, real};
use gpui::{Entity, Modifiers, MouseButton, VisualTestContext, px};
use std::collections::BTreeMap;
use ui_kit::probe::Labels;

const NOTE: &str = "* TODO [#A] Task :t:\nDEADLINE: <2026-11-28 Sat 10:00>\nGo [[id:b][to b]] on <2026-12-01 Tue>.\n";

/// The most words a visible label has: "a few words at most", such as "Add end date".
const FEW: usize = 3;

/// What the session drew: each button's labels, and for each icon alone, the tooltip shown with the pointer resting on it.
#[derive(Default)]
struct Seen {
    labels: BTreeMap<String, Labels>,
    tips: BTreeMap<String, Option<String>>,
}

/// Where the pointer waits between buttons: on the page, under every popover.
const AWAY: gpui::Point<gpui::Pixels> = gpui::point(px(450.), px(790.));

fn rest(cx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
}

/// The tooltip shown in the last frame, by its text.
fn tooltip(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| {
        let c = cx.try_global::<ui_kit::Controls>()?;
        let shown = c.shown.iter().find_map(|s| s.strip_prefix("tooltip: "));
        shown.map(str::to_owned)
    })
}

/// Every button drawn in the last frame, added to `seen`; the pointer rests on each icon alone not tried yet, and the tooltip GPUI shows for it is kept.
fn collect(cx: &mut VisualTestContext, seen: &mut Seen) {
    cx.run_until_parked();
    let drawn: Vec<(String, Labels, gpui::Bounds<gpui::Pixels>)> = cx.update(|_, cx| {
        let c = cx.try_global::<ui_kit::Controls>().expect("controls drawn");
        let at = |n: &gpui::SharedString| c.drawn.get(n).copied();
        let buttons = c.buttons.iter();
        buttons
            .filter_map(|(n, l)| Some((n.to_string(), l.clone(), at(n)?)))
            .collect()
    });
    for (name, labels, bounds) in drawn {
        let alone = labels.text.trim().is_empty();
        seen.labels.insert(name.clone(), labels);
        if alone && !seen.tips.contains_key(&name) {
            rest(cx, AWAY);
            assert_eq!(tooltip(cx), None, "no tooltip with the pointer away");
            let now = cx.update(|_, cx| ui_kit::Controls::get(cx, &name));
            rest(cx, now.unwrap_or(bounds).center());
            seen.tips.insert(name, tooltip(cx));
        }
    }
    rest(cx, AWAY);
}

fn press(cx: &mut VisualTestContext, name: &str) {
    let at = super::nav_tests::bounds(cx, name).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

fn caret_at(shell: &Entity<Shell>, cx: &mut VisualTestContext, at: usize) {
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.update(cx, |p, cx| p.set_caret(at, cx));
    cx.run_until_parked();
}

/// Where the page draws text offset `at`, in the window.
fn point(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
    at: usize,
) -> gpui::Point<gpui::Pixels> {
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.read_with(cx, |p, _| p.point_of(at)).expect("drawn")
}

/// The words of a label: runs of letters; a value such as a date's numbers is no word.
fn words(text: &str) -> usize {
    let split = text.split(|c: char| !c.is_alphabetic());
    split.filter(|w| !w.is_empty()).count()
}

/// What breaks the rule for labels: an icon alone without an accessible label or a tooltip shown, or a visible label longer than a few words. A note's title in the link list is the note's own text, not a label.
fn problems(seen: &Seen) -> Vec<String> {
    let mut out = Vec::new();
    for (name, l) in &seen.labels {
        if l.text.trim().is_empty() {
            if l.label.trim().is_empty() {
                out.push(format!("{name}: an icon alone with no accessible label"));
            }
            let tip = seen.tips.get(name).cloned().flatten();
            if tip.is_none_or(|t| t.trim().is_empty()) {
                out.push(format!("{name}: an icon alone shows no tooltip"));
            }
        } else if !name.starts_with("note-") && words(&l.text) > FEW {
            out.push(format!(
                "{name}: the label {:?} is more than a few words",
                l.text
            ));
        }
    }
    out
}

#[test]
fn icons_alone_have_a_label_and_a_tooltip_and_labels_are_a_few_words() {
    let dir = tempfile::tempdir().unwrap();
    let a = real(&dir).join("a.org");
    std::fs::write(&a, NOTE).unwrap();
    std::fs::write(
        real(&dir).join("b.org"),
        "* B\n:PROPERTIES:\n:ID: b\n:END:\n",
    )
    .unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, a);
    let mut seen = Seen::default();
    collect(cx, &mut seen);
    caret_at(&shell, cx, NOTE.find("to b").unwrap() + 1);
    collect(cx, &mut seen);
    cx.simulate_keystrokes(&cmd("k"));
    collect(cx, &mut seen);
    cx.simulate_keystrokes("escape");
    caret_at(&shell, cx, NOTE.len());
    let date = point(&shell, cx, NOTE.find("<2026-11-28").unwrap());
    cx.simulate_click(gpui::point(date.x + px(8.), date.y), Modifiers::none());
    collect(cx, &mut seen);
    for name in ["picker-time", "picker-repeat", "picker-date", "kind"] {
        press(cx, name);
        collect(cx, &mut seen);
    }
    cx.simulate_keystrokes("escape escape");
    let page = shell.read_with(cx, |s, _| s.page.clone());
    for chip in [0, 1] {
        let p = page
            .read_with(cx, |p, _| p.chip_point(0, chip))
            .expect("a chip");
        cx.simulate_click(p, Modifiers::none());
        assert!(
            page.read_with(cx, |p, _| p.has_overlay()),
            "chip {chip} opens a menu"
        );
        collect(cx, &mut seen);
        cx.simulate_keystrokes("escape");
    }
    let text = point(&shell, cx, NOTE.find("Go").unwrap());
    cx.simulate_mouse_down(text, MouseButton::Right, Modifiers::none());
    collect(cx, &mut seen);
    for name in [
        "back",
        "close",
        "link-open",
        "date-done",
        "kind",
        "menu-Copy",
        "menu-DONE",
    ] {
        assert!(seen.labels.contains_key(name), "the session drew {name}");
    }
    let problems = problems(&seen);
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn the_check_catches_a_bare_icon_and_a_long_label() {
    let bare = Labels {
        text: "".into(),
        label: "".into(),
        disabled: false,
    };
    let long = Labels {
        text: "Add an end date to this one".into(),
        label: "Add an end date to this one".into(),
        disabled: false,
    };
    let seen = Seen {
        labels: BTreeMap::from([("x".to_owned(), bare), ("y".to_owned(), long)]),
        tips: BTreeMap::from([("x".to_owned(), None)]),
    };
    assert_eq!(problems(&seen).len(), 3);
}
