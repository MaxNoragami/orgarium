//! The heading, checkbox, date, and page keys on the text page: each edits the text as its command does, and the date keys open the picker. What each command does to Org is checked against Emacs in `org_text`; these tests hold the keys.
mod common;
use common::pick::{click, org, picking};
use common::{app, open, reload};
use gpui::{Entity, VisualTestContext};
use note_page::TextPage;
use org_text::Selection;

fn caret(view: &Entity<TextPage>, cx: &mut VisualTestContext, at: usize) {
    view.update(cx, |v, cx| v.set_caret(at, cx));
    cx.run_until_parked();
}

fn head(view: &Entity<TextPage>, cx: &mut VisualTestContext) -> usize {
    view.read_with(cx, |v, _| v.editor.sel.head)
}

/// A note, the first text the caret starts after, and the steps: keys, or `type ` and text, and the note after; a note after that ends in `…` is its start.
type Keys = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

const EDITS: [Keys; 8] = [
    (
        "* Plan\nbody\n",
        "\n",
        &[
            ("alt-t", "* TODO Plan\nbody\n"),
            ("alt-t", "* DONE Plan\nCLOSED: […"),
            ("alt-shift-t", "* TODO Plan\nbody\n"),
            ("alt-p", "* TODO [#B] Plan\nbody\n"),
            ("alt-p alt-p", "* TODO Plan\nbody\n"),
            ("alt-shift-p alt-shift-p", "* TODO [#C] Plan\nbody\n"),
            ("ctrl-z", "* TODO [#B] Plan\nbody\n"),
        ],
    ),
    (
        "* Plan :a:\nbody\n",
        "\n",
        &[
            ("alt-q", "* Plan :a:\nbody\n"),
            ("type :b", "* Plan :a:b:\nbody\n"),
        ],
    ),
    (
        "- [ ] milk\n  cold\n- eggs\n",
        "  ",
        &[("alt-x", "- [X] milk\n  cold\n- eggs\n")],
    ),
    (
        "- [ ] milk\n  cold\n- eggs\n",
        "cold\n- ",
        &[("alt-x", "- [ ] milk\n  cold\n- eggs\n")],
    ),
    (
        "* a\n** b\n- item\n",
        "** ",
        &[
            ("shift-tab", "* a\n* b\n- item\n"),
            ("shift-tab", "* a\n* b\n- item\n"),
            ("tab", "* a\n** b\n- item\n"),
        ],
    ),
    (
        "* a\n** b\n- item\n",
        "* ",
        &[
            ("alt-shift-right", "** a\n*** b\n- item\n"),
            ("alt-shift-left", "* a\n** b\n- item\n"),
        ],
    ),
    (
        "* a\n** b\n- item\n",
        "- ",
        &[("tab", "* a\n** b\n  - item\n")],
    ),
    (
        "Before\n\n#+begin_quote\nQuoted\n#+end_quote\n",
        "#+begin_quote\n",
        &[("backspace", "Before\n\nQuoted\n")],
    ),
];

#[test]
fn each_key_edits_the_text_as_its_command_does() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    for (note, after, steps) in EDITS {
        reload(&view, cx, note);
        caret(&view, cx, note.find(after).unwrap() + after.len());
        for (keys, want) in steps {
            match keys.strip_prefix("type ") {
                Some(text) => cx.simulate_input(text),
                None => cx.simulate_keystrokes(keys),
            }
            let now = org(&view, cx);
            match want.strip_suffix('…') {
                Some(start) => assert!(now.starts_with(start), "{note:?} {keys}: {now:?}"),
                None => assert_eq!(now, *want, "{note:?} {keys}"),
            }
        }
    }
}

/// A note, the text the caret starts after, a date key, the date the picker opens on if the note has one, and what Done writes: the start and end of the note after, and words it must not hold.
type DateKey = (
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    (&'static str, &'static str),
    &'static [&'static str],
);

const PLAIN: &[&str] = &["SCHEDULED", "DEADLINE"];

const DATE_KEYS: [DateKey; 6] = [
    (
        "* Plan\nbody\n",
        "* ",
        "alt-d",
        None,
        ("* Plan\nDEADLINE: <", ">\nbody\n"),
        &[],
    ),
    (
        "* Plan\nSCHEDULED: <2026-11-20 Fri>\nbody\n",
        "\n",
        "alt-s",
        Some("<2026-11-20 Fri>"),
        ("* Plan\nSCHEDULED: <2026-11-20 Fri>\nbody\n", ""),
        &[],
    ),
    (
        "* Plan\nMeet on \n",
        "on ",
        "alt-.",
        None,
        ("* Plan\nMeet on <20", ">\n"),
        PLAIN,
    ),
    (
        "* Plan\nMeet on \n",
        "on ",
        "alt-s",
        None,
        ("* Plan\nMeet on <20", ">\n"),
        PLAIN,
    ),
    (
        "* Plan\nMeet on \n",
        "on ",
        "alt-d",
        None,
        ("* Plan\nMeet on <20", ">\n"),
        PLAIN,
    ),
    (
        "* Plan\n\n",
        "* Plan\n",
        "alt-s",
        None,
        ("* Plan\n<20", ">\n"),
        PLAIN,
    ),
];

#[test]
fn date_keys_open_the_picker_which_holds_the_keys_and_writes_on_done_alone() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    for (note, after, key, opens_on, (start, end), absent) in DATE_KEYS {
        reload(&view, cx, note);
        caret(&view, cx, note.find(after).unwrap() + after.len());
        cx.simulate_keystrokes(key);
        assert!(picking(&view, cx), "{key} opens the picker in {note:?}");
        if let Some(date) = opens_on {
            let shown = view.read_with(cx, |v, _| v.picking());
            assert_eq!(shown.as_deref(), Some(date), "{key} in {note:?}");
        }
        cx.simulate_keystrokes("alt-t");
        assert_eq!(org(&view, cx), note, "the picker has the keys");
        cx.simulate_keystrokes("escape");
        assert!(!picking(&view, cx));
        assert_eq!(org(&view, cx), note, "Escape writes nothing");
        cx.simulate_keystrokes(key);
        click(cx, "date-done");
        let now = org(&view, cx);
        let written = now.starts_with(start) && now.ends_with(end);
        assert!(written, "{key} in {note:?}: {now:?}");
        assert!(absent.iter().all(|w| !now.contains(w)), "{now:?}");
    }
}

#[test]
fn page_down_and_up_move_the_caret_by_a_page() {
    let text: String = (0..200).map(|n| format!("Line {n}\n")).collect();
    let mut cx = app();
    let (view, cx) = open(&mut cx, &text);
    caret(&view, cx, 0);
    let line = |cx: &mut VisualTestContext| {
        let h = head(&view, cx);
        text[..h].matches('\n').count()
    };
    cx.simulate_keystrokes("pagedown");
    let down = line(cx);
    assert!(down > 10 && down < 60, "a page down: line {down}");
    cx.simulate_keystrokes("pagedown");
    assert!(line(cx) > down + 10, "and another");
    cx.simulate_keystrokes("pageup pageup");
    assert_eq!(line(cx), 0, "back to the top");
    cx.simulate_keystrokes("shift-pagedown");
    let sel = view.read_with(cx, |v, _| v.editor.sel);
    assert_eq!(sel.anchor, 0);
    assert!(sel.head > 0);
    let end = text.len();
    view.update(cx, |v, cx| {
        v.editor.set_selection(Selection::caret(end - 3));
        cx.notify();
    });
    cx.simulate_keystrokes("pagedown");
    assert_eq!(head(&view, cx), end, "the last page goes to the end");
}

#[test]
fn on_macos_an_option_chord_types_its_character_and_ctrl_runs_the_command() {
    let mut cx = app();
    let (view, cx) = common::open_with(&mut cx, "* Plan\n", true);
    caret(&view, cx, 2);
    let option_s = gpui::Keystroke {
        modifiers: gpui::Modifiers {
            alt: true,
            ..Default::default()
        },
        key: "s".into(),
        key_char: Some("ß".into()),
    };
    cx.update(|window, cx| window.dispatch_keystroke(option_s, cx));
    cx.run_until_parked();
    assert!(!picking(&view, cx), "Option+S opens no picker");
    assert_eq!(org(&view, cx), "* ßPlan\n", "Option+S types ß");
    cx.simulate_keystrokes("ctrl-s");
    assert!(picking(&view, cx), "Ctrl+S opens the picker");
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("ctrl-t");
    assert_eq!(org(&view, cx), "* TODO ßPlan\n");
}

#[test]
fn a_priority_key_after_any_other_input_starts_from_the_default() {
    let mut cx = app();
    let (view, cx) = open(&mut cx, "* Plan\n");
    caret(&view, cx, 2);
    cx.simulate_keystrokes("alt-p alt-p alt-p");
    assert_eq!(org(&view, cx), "* Plan\n", "B, A, then none");
    cx.simulate_keystrokes("alt-d escape");
    assert_eq!(org(&view, cx), "* Plan\n", "the picker opened and closed");
    cx.simulate_keystrokes("alt-p");
    assert_eq!(
        org(&view, cx),
        "* [#B] Plan\n",
        "the default, not the lowest"
    );
    cx.simulate_keystrokes("alt-p alt-p alt-p");
    assert_eq!(
        org(&view, cx),
        "* [#C] Plan\n",
        "pressed again from none: the lowest"
    );
    cx.simulate_keystrokes("alt-p alt-p alt-p");
    cx.simulate_keystrokes("right left");
    cx.simulate_keystrokes("alt-p");
    assert_eq!(
        org(&view, cx),
        "* [#B] Plan\n",
        "keys between, though the caret is back"
    );
}
