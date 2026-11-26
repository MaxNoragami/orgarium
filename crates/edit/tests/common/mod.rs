//! Helpers shared by the editing tests.
#![allow(dead_code)]
use folio_edit::{Editor, Pos, Selection};

pub fn editor(org: &str) -> Editor {
    Editor::new(folio_org::parse(org))
}

pub fn caret(e: &mut Editor, block: usize, offset: usize) {
    e.set_selection(Selection::caret(Pos::new(block, offset)));
}

pub fn select(e: &mut Editor, a: (usize, usize), b: (usize, usize)) {
    e.set_selection(Selection {
        anchor: Pos::new(a.0, a.1),
        head: Pos::new(b.0, b.1),
    });
}

pub fn type_keys(e: &mut Editor, s: &str) {
    for c in s.chars() {
        e.type_text(c.encode_utf8(&mut [0; 4]));
    }
}

/// Saved Org parses back to the same structure.
pub fn stable(e: &Editor) -> String {
    let org = e.org();
    let mut a = e.doc.clone();
    a.forget_sources();
    let mut b = folio_org::parse(&org);
    b.forget_sources();
    let kinds = |d: &folio_doc::Document| {
        d.blocks
            .iter()
            .filter(|b| folio_edit::text(b).is_none_or(|t| !t.text.is_empty()))
            .map(|b| format!("{:?}", std::mem::discriminant(&b.kind)))
            .collect::<Vec<_>>()
    };
    assert_eq!(kinds(&a), kinds(&b), "structure changed on reload:\n{org}");
    org
}
