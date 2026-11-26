//! Quote, center and special blocks.
#![allow(unused_imports)]
mod common;
use common::*;
use folio_doc::MarkKind;
use folio_edit::{Dir, Editor, Pos, Selection, Unit};

#[test]
fn quotes_are_edited_in_place() {
    let src = "Before\n\n#+begin_quote\nA quoted line.\n#+end_quote\n\nAfter\n";
    let mut e = editor(src);
    // The quoted paragraph is block 2 (fences are blocks 1 and 3).
    caret(&mut e, 2, 1);
    type_keys(&mut e, "n");
    assert_eq!(
        e.org(),
        "Before\n\n#+begin_quote\nAn quoted line.\n#+end_quote\n\nAfter\n"
    );
    let end = e.len(2);
    caret(&mut e, 2, end);
    e.enter();
    type_keys(&mut e, "Second.");
    e.enter();
    e.enter();
    type_keys(&mut e, "Outside.");
    assert_eq!(
        e.org(),
        "Before\n\n#+begin_quote\nAn quoted line.\n\nSecond.\n#+end_quote\nOutside.\n\nAfter\n"
    );
}

#[test]
fn backspace_at_a_quote_start_unwraps_it() {
    let mut e = editor("#+begin_quote\nWise words.\n#+end_quote\n");
    caret(&mut e, 1, 0);
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.org(), "Wise words.\n");
}

#[test]
fn angle_bracket_starts_a_quote() {
    let mut e = editor("");
    type_keys(&mut e, "> Know thyself.");
    assert_eq!(e.org(), "#+begin_quote\nKnow thyself.\n#+end_quote\n");
}

#[test]
fn deleting_across_a_fence_keeps_the_file_well_formed() {
    let mut e = editor("Intro\n\n#+begin_quote\nQuoted\n#+end_quote\n\nOutro\n");
    // From inside "Intro" into the quoted paragraph: the opening fence goes.
    select(&mut e, (0, 2), (2, 3));
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.org(), "Inted\n\nOutro\n");
}
