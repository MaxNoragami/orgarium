//! Editing behaviour, checked through the Org it produces.
use folio_doc::MarkKind;
use folio_edit::{Dir, Editor, Pos, Selection, Unit};

fn editor(org: &str) -> Editor {
    Editor::new(folio_org::parse(org))
}

fn caret(e: &mut Editor, block: usize, offset: usize) {
    e.set_selection(Selection::caret(Pos::new(block, offset)));
}

fn select(e: &mut Editor, a: (usize, usize), b: (usize, usize)) {
    e.set_selection(Selection {
        anchor: Pos::new(a.0, a.1),
        head: Pos::new(b.0, b.1),
    });
}

fn type_keys(e: &mut Editor, s: &str) {
    for c in s.chars() {
        e.type_text(c.encode_utf8(&mut [0; 4]));
    }
}

/// Saved Org parses back to the same structure.
fn stable(e: &Editor) -> String {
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

#[test]
fn write_a_note_from_blank() {
    let mut e = editor("");
    type_keys(&mut e, "* Title");
    e.enter();
    type_keys(&mut e, "Buy a ");
    e.toggle_mark(MarkKind::Bold);
    type_keys(&mut e, "red");
    e.toggle_mark(MarkKind::Bold);
    type_keys(&mut e, " notebook");
    e.enter();
    type_keys(&mut e, "- milk");
    e.enter();
    type_keys(&mut e, "[ ] eggs");
    e.enter();
    type_keys(&mut e, "bread");
    e.enter();
    e.enter();
    type_keys(&mut e, "1. first");
    e.enter();
    type_keys(&mut e, "second");
    e.enter();
    e.enter();
    type_keys(&mut e, "Done.");
    assert_eq!(
        stable(&e),
        "* Title\nBuy a *red* notebook\n\n- milk\n- [ ] eggs\n- [ ] bread\n1. first\n2. second\nDone.\n"
    );
}

#[test]
fn editing_at_the_edges_of_bold_keeps_it() {
    let mut e = editor("A *ripe* apple\n");
    caret(&mut e, 0, 3);
    e.delete(Dir::Back, Unit::Grapheme);
    type_keys(&mut e, "R");
    assert_eq!(e.org(), "A *Ripe* apple\n");
    caret(&mut e, 0, 6);
    e.delete(Dir::Back, Unit::Grapheme);
    type_keys(&mut e, "E");
    assert_eq!(e.org(), "A *RipE* apple\n");
    select(&mut e, (0, 3), (0, 5));
    type_keys(&mut e, "xy");
    assert_eq!(e.org(), "A *RxyE* apple\n");
    caret(&mut e, 0, 6);
    type_keys(&mut e, " ");
    assert_eq!(e.org(), "A *RxyE*  apple\n");
}

#[test]
fn deleting_a_bold_word_removes_its_markers() {
    let mut e = editor("A *ripe* apple\n");
    select(&mut e, (0, 2), (0, 7));
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.org(), "A apple\n");
}

#[test]
fn bold_inside_a_word_survives_saving() {
    let mut e = editor("ripe\n");
    select(&mut e, (0, 1), (0, 3));
    e.toggle_mark(MarkKind::Bold);
    let org = e.org();
    assert_eq!(org, "r\u{200B}*ip*\u{200B}e\n");
    let back = Editor::new(folio_org::parse(&org));
    assert_eq!(back.rich(0).marks.len(), 1);
    assert_eq!(back.rich(0).text, "ripe", "separators stay out of the text");
    assert_eq!(back.org(), org, "and come back on save");
}

#[test]
fn cross_block_delete_undo_redo() {
    let src = "First para\n\nSecond *bold* para\n\n- item\n";
    let mut e = editor(src);
    select(&mut e, (0, 6), (2, 2));
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.org(), "First em\n");
    assert!(e.undo());
    assert_eq!(e.org(), src);
    assert!(e.redo());
    assert_eq!(e.org(), "First em\n");
}

#[test]
fn typing_is_one_undo_step_until_the_caret_moves() {
    let mut e = editor("ab\n");
    caret(&mut e, 0, 2);
    type_keys(&mut e, "cde");
    caret(&mut e, 0, 0);
    type_keys(&mut e, "X");
    e.undo();
    assert_eq!(e.org(), "abcde\n");
    e.undo();
    assert_eq!(e.org(), "ab\n");
}

#[test]
fn ordered_lists_renumber() {
    let mut e = editor("1. a\n2. b\n");
    caret(&mut e, 0, 1);
    e.enter();
    type_keys(&mut e, "x");
    assert_eq!(e.org(), "1. a\n2. x\n3. b\n");
    caret(&mut e, 1, 0);
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.org(), "1. a\nx\n1. b\n");
}

#[test]
fn tab_nests_items_with_their_children() {
    let mut e = editor("- a\n- b\n  - c\n- d\n");
    caret(&mut e, 1, 0);
    e.indent(false);
    assert_eq!(e.org(), "- a\n  - b\n    - c\n- d\n");
    e.indent(true);
    assert_eq!(e.org(), "- a\n- b\n  - c\n- d\n");
}

#[test]
fn backspace_unwraps_then_joins() {
    let mut e = editor("* Head\nPara one\n\nPara two\n");
    caret(&mut e, 0, 0);
    e.delete(Dir::Back, Unit::Grapheme);
    // Two paragraphs need a blank line in Org, or they would merge.
    assert_eq!(e.org(), "Head\n\nPara one\n\nPara two\n");
    caret(&mut e, 2, 0);
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.org(), "Head\n\nPara onePara two\n");
}

#[test]
fn enter_in_a_heading_writes_below_its_planning() {
    let mut e = editor("* TODO Task\nDEADLINE: <2025-05-28 Wed 23:00>\nBody\n");
    caret(&mut e, 0, 4);
    e.enter();
    type_keys(&mut e, "Note");
    assert_eq!(
        stable(&e),
        "* TODO Task\nDEADLINE: <2025-05-28 Wed 23:00>\nNote\n\nBody\n"
    );
}

#[test]
fn atoms_delete_as_one_unit() {
    let mut e = editor("Due <2025-01-01 Wed> now\n");
    caret(&mut e, 0, 4 + '\u{FFFC}'.len_utf8());
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.org(), "Due  now\n");
}

#[test]
fn copy_and_paste_keep_formatting() {
    let mut e = editor("One *two* three\n\nFour\n");
    select(&mut e, (0, 4), (0, 7));
    let copied = e.copy_org();
    assert_eq!(copied, "*two*");
    assert_eq!(e.copy_plain(), "two");
    caret(&mut e, 2, 4);
    e.paste_org(&copied);
    // Bold right after a letter needs a zero-width space for Org to see it.
    assert_eq!(e.org(), "One *two* three\n\nFour\u{200B}*two*\n");
    select(&mut e, (0, 4), (2, 2));
    let multi = e.copy_org();
    caret(&mut e, 2, 0);
    e.paste_org(&multi);
    assert_eq!(
        e.org(),
        "One *two* three\n\n*two* three\n\nFoFour\u{200B}*two*\n"
    );
}

#[test]
fn paste_plain_lines_become_blocks() {
    let mut e = editor("- a\n");
    caret(&mut e, 0, 1);
    e.paste_plain("b\nc");
    assert_eq!(e.org(), "- ab\n- c\n");
}

#[test]
fn heading_shortcuts_and_levels() {
    let mut e = editor("Plain\n");
    e.set_heading(2);
    assert_eq!(e.org(), "** Plain\n");
    e.set_heading(0);
    assert_eq!(e.org(), "Plain\n");
}

#[test]
fn unedited_blocks_stay_byte_identical() {
    let src = "#+title: X\n\n| a  |  b |\n|----+----|\n\nPara   with   spaces\n";
    let mut e = editor(src);
    caret(&mut e, 2, 4);
    type_keys(&mut e, "!");
    assert_eq!(
        e.org(),
        "#+title: X\n\n| a  |  b |\n|----+----|\n\nPara!   with   spaces\n"
    );
}

#[test]
fn typing_org_syntax_formats_live() {
    let mut e = editor("");
    type_keys(
        &mut e,
        "a *bold* and /it/ on <2025-05-28 Wed 23:00> with $x^2$ and \\alpha ok",
    );
    let r = e.rich(0);
    assert_eq!(r.marks.len(), 2, "{:?}", r.marks);
    assert_eq!(r.atoms.len(), 3, "timestamp, math, entity: {:?}", r.atoms);
    assert!(!r.text.contains(['*', '/', '<', '$', '\\']), "{:?}", r.text);
    assert_eq!(
        e.org(),
        "a *bold* and /it/ on <2025-05-28 Wed 23:00> with $x^2$ and \\alpha ok\n"
    );
}

#[test]
fn undo_after_live_formatting_keeps_the_characters() {
    let mut e = editor("");
    type_keys(&mut e, "x *y*");
    assert_eq!(e.rich(0).text, "x y");
    e.undo();
    assert_eq!(e.rich(0).text, "x *y*");
    assert!(e.rich(0).marks.is_empty());
}

#[test]
fn links_and_urls_format_when_closed() {
    let mut e = editor("");
    type_keys(
        &mut e,
        "see [[https://orgmode.org][Org]] or https://example.com/a.",
    );
    let r = e.rich(0);
    assert_eq!(r.text, "see Org or https://example.com/a.");
    assert_eq!(r.marks.len(), 2, "{:?}", r.marks);
    assert_eq!(
        e.org(),
        "see [[https://orgmode.org][Org]] or https://example.com/a.\n"
    );
}

#[test]
fn ordinary_punctuation_stays_text() {
    let mut e = editor("");
    type_keys(
        &mut e,
        "2 * 3 = 6, x=1, snake_case, a/b/c and <not a date>.",
    );
    assert!(e.rich(0).marks.is_empty() && e.rich(0).atoms.is_empty());
}

#[test]
fn link_the_selection_then_edit_and_remove_it() {
    let mut e = editor("Read the manual today\n");
    select(&mut e, (0, 9), (0, 15));
    e.set_link("https://orgmode.org/manual");
    assert_eq!(
        e.org(),
        "Read the [[https://orgmode.org/manual][manual]] today\n"
    );
    caret(&mut e, 0, 11);
    let link = e.link_at(e.sel.head).unwrap();
    assert_eq!(
        (link.kind, link.range.clone()),
        (folio_edit::LinkKind::Described, 9..15)
    );
    e.set_link("id:ABC");
    assert_eq!(e.org(), "Read the [[id:ABC][manual]] today\n");
    assert!(e.remove_link());
    assert_eq!(e.org(), "Read the manual today\n");
}

#[test]
fn bare_links_and_urls_at_the_caret() {
    let mut e = editor("See [[id:X]] and https://a.org now\n");
    caret(&mut e, 0, 4);
    assert_eq!(e.link_at(e.sel.head).unwrap().target, "id:X");
    let url_at = e.rich(0).text.find("https").unwrap() + 3;
    caret(&mut e, 0, url_at);
    let url = e.link_at(e.sel.head).unwrap();
    assert_eq!(
        (url.kind, url.target.as_str()),
        (folio_edit::LinkKind::Url, "https://a.org")
    );
    assert!(!e.remove_link(), "plain URLs are links in Org");
}

#[test]
fn completing_a_link_replaces_the_typed_query() {
    let mut e = editor("");
    type_keys(&mut e, "see [[kan");
    let end = e.sel.head.offset;
    e.insert_link(4..end, "id:32b7", "Kant's Synthesis");
    type_keys(&mut e, " next");
    assert_eq!(e.org(), "see [[id:32b7][Kant's Synthesis]] next\n");
}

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

#[test]
fn backspacing_back_to_bold_then_typing_is_bold() {
    let mut e = editor("");
    e.toggle_mark(MarkKind::Bold);
    type_keys(&mut e, "bold");
    e.toggle_mark(MarkKind::Bold);
    type_keys(&mut e, " more");
    for _ in 0..5 {
        e.delete(Dir::Back, Unit::Grapheme);
    }
    type_keys(&mut e, "er");
    assert_eq!(e.org(), "*bolder*\n");
}
