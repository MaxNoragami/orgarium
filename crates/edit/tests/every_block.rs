//! The hard rule: every block can be reached with the arrows, gone
//! through, edited and deleted.
mod common;
use common::*;
use folio_edit::{Dir, Unit};

/// One of each block that has no text of its own, between paragraphs.
const NOTE: &str = "\
#+author: me
* Heading :tag:
SCHEDULED: <2026-11-28 Sat>
:PROPERTIES:
:ID: x1
:END:
Before the table.

| a | b |
|---+---|
| 1 | 2 |
Between.

\\begin{align}
a = b
\\end{align}
Then results.

: fixed width
After.
";

fn kind(e: &folio_edit::Editor, i: usize) -> String {
    format!("{:?}", e.doc.blocks[i].kind)
        .split('(')
        .next()
        .unwrap_or("")
        .to_owned()
}

/// Blocks without text of their own, by index.
fn closed(e: &folio_edit::Editor) -> Vec<usize> {
    (0..e.doc.blocks.len())
        .filter(|&i| e.opens_as_text(i))
        .collect()
}

#[test]
fn arrows_go_into_and_through_every_block() {
    let mut e = editor(NOTE);
    let all = closed(&e);
    assert_eq!(
        all.len(),
        5,
        "{:?}",
        (0..e.doc.blocks.len())
            .map(|i| kind(&e, i))
            .collect::<Vec<_>>()
    );
    // From the end, Left all the way to the start: every block on the way
    // opens as text, and the note is unchanged after.
    let last = e.doc.blocks.len() - 1;
    caret(&mut e, last, 6);
    let mut opened = std::collections::BTreeSet::new();
    for _ in 0..2000 {
        if let Some(i) = e.raw_block() {
            opened.insert(i);
        }
        let before = e.sel;
        e.move_caret(Dir::Back, Unit::Grapheme, false);
        if e.sel == before && e.raw_block().is_none() {
            break;
        }
    }
    let last = e.doc.blocks.len() - 1;
    caret(&mut e, last, 0);
    assert_eq!(e.org(), NOTE, "going through changes nothing");
    assert!(opened.len() >= all.len(), "opened {opened:?}");
}

#[test]
fn every_block_can_be_edited_and_deleted() {
    let base = editor(NOTE);
    for i in closed(&base) {
        let name = kind(&base, i);
        // Edit: open it, add to its text, leave.
        let mut e = editor(NOTE);
        assert!(e.open_raw(i, usize::MAX), "{name} opens");
        type_keys(&mut e, "z");
        let last = e.doc.blocks.len() - 1;
        caret(&mut e, last, 0);
        assert_ne!(e.org(), NOTE, "{name}: the edit stays");
        // Delete: open it, select its text, Backspace, leave.
        let mut e = editor(NOTE);
        e.open_raw(i, 0);
        let len = e.len(i);
        select(&mut e, (i, 0), (i, len));
        e.delete(Dir::Back, Unit::Grapheme);
        let last = e.doc.blocks.len() - 1;
        caret(&mut e, last, 0);
        assert_eq!(
            e.doc.blocks.len(),
            base.doc.blocks.len() - 1,
            "{name}: gone"
        );
        assert!(
            !(0..e.doc.blocks.len()).any(|j| kind(&e, j) == name && name != "Paragraph")
                || closed(&e).len() < closed(&base).len(),
            "{name} deleted"
        );
    }
}

#[test]
fn the_title_opens_as_its_line_and_can_go() {
    let mut e = editor("#+title: Hello\n\nBody\n");
    caret(&mut e, 0, 0);
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.rich(0).text, "#+title: Hello", "Backspace shows the line");
    assert_eq!(e.sel.head, folio_edit::Pos::new(0, 9));
    // A new key, then back to a title.
    select(&mut e, (0, 2), (0, 7));
    type_keys(&mut e, "subtitle");
    caret(&mut e, 1, 0);
    assert_eq!(e.org(), "#+subtitle: Hello\n\nBody\n");
    // Deleted whole: gone.
    let mut e = editor("#+title: Hello\n\nBody\n");
    caret(&mut e, 0, 0);
    e.move_caret(Dir::Back, Unit::Grapheme, false);
    select(&mut e, (0, 0), (0, 14));
    e.delete(Dir::Back, Unit::Grapheme);
    caret(&mut e, 1, 0);
    assert_eq!(e.org(), "Body\n");
}

#[test]
fn a_setting_is_edited_in_place_and_opens_as_its_line() {
    let mut e = editor("#+author: me\n\nBody\n");
    caret(&mut e, 0, 2);
    type_keys(&mut e, "!");
    assert_eq!(e.org(), "#+author: me!\n\nBody\n", "the value is text");
    caret(&mut e, 0, 0);
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.rich(0).text, "#+author: me!", "Backspace shows the line");
    select(&mut e, (0, 2), (0, 8));
    type_keys(&mut e, "creator");
    caret(&mut e, 1, 0);
    assert_eq!(e.org(), "#+creator: me!\n\nBody\n");
    // Gone: Backspace into the line, select it all, delete.
    let mut e = editor("#+author: me\n\nBody\n");
    caret(&mut e, 0, 0);
    e.move_caret(Dir::Back, Unit::Grapheme, false);
    select(&mut e, (0, 0), (0, 12));
    e.delete(Dir::Back, Unit::Grapheme);
    caret(&mut e, 1, 0);
    assert_eq!(e.org(), "Body\n");
}
