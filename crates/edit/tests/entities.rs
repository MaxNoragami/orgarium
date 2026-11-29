//! Typing next to an entity keeps it an entity.
mod common;
use common::*;
use org_edit::Dir;
use org_model::ATOM;

#[test]
fn a_letter_typed_after_an_entity_gets_braces_between() {
    let mut e = editor("\\alpha x\n");
    caret(&mut e, 0, ATOM.len_utf8());
    type_keys(&mut e, "l");
    assert_eq!(e.org(), "\\alpha{}l x\n");
    assert_eq!(stable(&e), "\\alpha{}l x\n");
}

#[test]
fn deleting_the_space_after_an_entity_keeps_it() {
    let mut e = editor("\\beta word\n");
    caret(&mut e, 0, ATOM.len_utf8());
    e.delete(Dir::Forward, org_edit::Unit::Grapheme);
    assert_eq!(e.org(), "\\beta{}word\n");
}

#[test]
fn an_entity_with_braces_is_written_once() {
    let mut e = editor("\\alpha{}b\n");
    caret(&mut e, 0, ATOM.len_utf8() + 1);
    type_keys(&mut e, "c");
    assert_eq!(e.org(), "\\alpha{}bc\n");
}
