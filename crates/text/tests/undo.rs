//! Undo and redo replay the edits of each step. Random edits, undos, and redos give the same text as a history of whole-text snapshots, and the same blocks as a fresh read.
use org_text::{Dir, Note, Selection, TextEditor, Unit};
use testkit::{Rng, random};

/// The reference: the text before each step, and the text each undo left.
#[derive(Default)]
struct Snapshots {
    undo: Vec<(String, Selection)>,
    redo: Vec<(String, Selection)>,
}

/// One random action on `e`, as a user makes it: keys, commands, caret moves, pauses, undo, and redo.
fn act(rng: &mut Rng, e: &mut TextEditor, seeds: &[String]) -> String {
    let text = e.text().to_owned();
    match rng.below(12) {
        0 | 1 => {
            let s = ["x", "y", " ", "z"][rng.below(4)];
            e.type_text(s);
            format!("type {s:?}")
        }
        2 => {
            let s = random::insertion(rng, seeds);
            e.type_text(&s);
            format!("paste {s:?}")
        }
        3 => {
            let dir = [Dir::Back, Dir::Forward][rng.below(2)];
            let unit = [Unit::Grapheme, Unit::Word][rng.below(2)];
            e.delete(dir, unit);
            format!("delete {dir:?} {unit:?}")
        }
        4 => {
            e.enter();
            "enter".into()
        }
        5 => {
            let at = random::boundary(rng, &text);
            e.set_selection(Selection::caret(at));
            format!("caret {at}")
        }
        6 => {
            let r = random::range(rng, &text);
            e.set_selection(Selection {
                anchor: r.start,
                head: r.end,
            });
            format!("select {r:?}")
        }
        7 => {
            let mark = ['*', '/', '~'][rng.below(3)];
            e.toggle_mark(mark);
            format!("mark {mark}")
        }
        8 => {
            let out = rng.one_in(2);
            e.indent_items(out);
            format!("indent items, out {out}")
        }
        9 => {
            e.break_undo_group();
            "pause".into()
        }
        10 => format!("undo {}", e.undo()),
        _ => format!("redo {}", e.redo()),
    }
}

/// Follow `what` in the reference: a new step keeps the text before it; undo and redo move texts between the lists.
fn follow(
    s: &mut Snapshots,
    what: &str,
    before: (String, Selection),
    e: &TextEditor,
    steps: usize,
) {
    if what == "undo true" {
        let (text, sel) = s.undo.pop().expect("a snapshot to undo to");
        s.redo.push(before);
        assert_eq!((e.text(), e.sel), (text.as_str(), sel), "undo");
    } else if what == "redo true" {
        let (text, sel) = s.redo.pop().expect("a snapshot to redo to");
        s.undo.push(before);
        assert_eq!((e.text(), e.sel), (text.as_str(), sel), "redo");
    } else if e.undo_steps() > steps {
        s.undo.push(before);
        s.redo.clear();
    } else if e.text() != before.0 && e.undo_steps() == steps {
        s.redo.clear();
    }
    assert_eq!(e.undo_steps(), s.undo.len(), "steps to undo");
}

#[test]
fn undo_and_redo_give_the_texts_of_whole_snapshots() {
    let seeds = testkit::seeds();
    let mut rng = Rng::new(11);
    for case in 0..testkit::cases(300) {
        let start = match rng.below(2) {
            0 => random::document(&mut rng, 12),
            _ => seeds[rng.below(seeds.len())].clone(),
        };
        let mut e = TextEditor::new(start);
        let mut s = Snapshots::default();
        let mut log = Vec::new();
        for step in 0..40 {
            let before = (e.text().to_owned(), e.sel);
            let steps = e.undo_steps();
            let what = act(&mut rng, &mut e, &seeds);
            log.push(what.clone());
            let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                follow(&mut s, &what, before.clone(), &e, steps);
                let fresh = Note::new(e.text());
                assert!(*e.note.doc() == *fresh.doc(), "blocks as a fresh read");
            }));
            if checked.is_err() {
                panic!(
                    "case {case} step {step}: {log:?}\n  text before: {:?}",
                    before.0
                );
            }
        }
        while e.undo() {}
        let first = s.undo.first().map_or(e.text(), |(t, _)| t.as_str());
        assert_eq!(e.text(), first, "case {case}: undo all the way back");
    }
}

#[test]
fn an_edit_the_history_did_not_make_leaves_nothing_to_undo() {
    let mut e = TextEditor::new("one\n");
    e.set_selection(Selection::caret(3));
    e.type_text("x");
    e.note.replace(0..0, "zero ");
    assert!(!e.undo(), "the steps no longer describe the text");
    assert_eq!(e.text(), "zero onex\n");
    e.type_text("y");
    assert!(e.undo());
    assert_eq!(e.text(), "zero onex\n");
    assert!(!e.undo());
}
