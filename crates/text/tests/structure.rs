//! Edits that change a note's structure: across blocks, in nested lists, at a quote's or a code block's fences, and on the settings lines. Each leaves the blocks a fresh read of the text gives.
use org_model::BlockKind;
use org_text::{Dir, Note, Selection, TextEditor, Unit};

fn at(e: &TextEditor, needle: &str) -> usize {
    e.text()
        .find(needle)
        .unwrap_or_else(|| panic!("{needle:?} in {:?}", e.text()))
}

fn select(e: &mut TextEditor, from: &str, to: &str) {
    let (anchor, head) = (at(e, from), at(e, to));
    e.set_selection(Selection { anchor, head });
}

/// The kind of each block, by name, after checking the blocks are those a fresh read gives.
fn kinds(e: &TextEditor) -> Vec<&'static str> {
    assert_eq!(e.note.doc(), Note::new(e.text()).doc(), "{:?}", e.text());
    let name = |k: &BlockKind| match k {
        BlockKind::Heading(_) => "heading",
        BlockKind::Planning(_) => "planning",
        BlockKind::Drawer(_) => "drawer",
        BlockKind::Keyword(_) => "keyword",
        BlockKind::Title(_) => "title",
        BlockKind::Paragraph(_) => "paragraph",
        BlockKind::ListItem(_) => "item",
        BlockKind::Footnote(_) => "footnote",
        BlockKind::Table(_) => "table",
        BlockKind::Begin(_) => "begin",
        BlockKind::End(_) => "end",
        BlockKind::Verbatim(_) => "verbatim",
        BlockKind::Literal(_) => "literal",
    };
    e.note.doc().blocks.iter().map(|b| name(&b.kind)).collect()
}

#[test]
fn typing_over_a_selection_across_blocks_joins_what_is_left() {
    let text = "* Plan :a:\nSCHEDULED: <2026-11-20 Fri>\n:PROPERTIES:\n:ID: x\n:END:\nText here\n| a |\n- item\n";
    let mut e = TextEditor::new(text);
    select(&mut e, "lan", "here");
    e.type_text("X");
    assert_eq!(e.text(), "* PXhere\n| a |\n- item\n");
    assert_eq!(kinds(&e), ["heading", "table", "item"]);
    select(&mut e, "here", "item");
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.text(), "* PXitem\n");
    assert_eq!(kinds(&e), ["heading"]);
    e.undo();
    e.undo();
    assert_eq!(e.text(), text, "each edit is one step back");
}

#[test]
fn deleting_the_line_break_between_blocks_joins_them_as_org_reads_them() {
    let mut e = TextEditor::new("- one\n- two\nAfter\n");
    e.set_selection(Selection::caret(at(&e, "\nAfter")));
    e.delete(Dir::Forward, Unit::Grapheme);
    assert_eq!(e.text(), "- one\n- twoAfter\n");
    assert_eq!(kinds(&e), ["item", "item"]);
    let mut e = TextEditor::new("Para\n* Head\n");
    e.set_selection(Selection::caret(at(&e, "* Head")));
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.text(), "Para* Head\n", "the heading line becomes text");
    assert_eq!(kinds(&e), ["paragraph"]);
}

#[test]
fn tab_nests_an_item_under_the_one_above_and_shift_tab_takes_it_back() {
    let mut e = TextEditor::new("- a\n- b\n- c\n");
    e.set_selection(Selection::caret(at(&e, "b")));
    assert!(e.indent_items(false));
    assert_eq!(e.text(), "- a\n  - b\n- c\n");
    e.set_selection(Selection::caret(at(&e, "b") + 1));
    e.enter();
    e.type_text("b2");
    assert_eq!(
        e.text(),
        "- a\n  - b\n  - b2\n- c\n",
        "Enter keeps the depth"
    );
    select(&mut e, "b\n", "b2");
    assert!(e.indent_items(false));
    assert_eq!(
        e.text(),
        "- a\n    - b\n    - b2\n- c\n",
        "a selection moves every item in it"
    );
    assert!(e.indent_items(true));
    assert!(e.indent_items(true));
    assert_eq!(e.text(), "- a\n- b\n- b2\n- c\n");
    assert!(!e.indent_items(true) || e.text() == "- a\n- b\n- b2\n- c\n");
    assert_eq!(kinds(&e), ["item"; 4]);
}

#[test]
fn a_nested_item_keeps_its_continuation_lines_with_it() {
    let mut e = TextEditor::new("1. one\n2. two\n   more\n3. three\n");
    e.set_selection(Selection::caret(at(&e, "two")));
    assert!(e.indent_items(false));
    assert_eq!(e.text(), "1. one\n  2. two\n     more\n3. three\n");
    assert_eq!(kinds(&e), ["item", "item", "item"]);
}

#[test]
fn backspace_at_the_start_of_a_quote_unwraps_it() {
    let text = "Before\n#+begin_quote\nQuoted\nlines\n#+end_quote\nAfter\n";
    let mut e = TextEditor::new(text);
    e.set_selection(Selection::caret(at(&e, "Quoted")));
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.text(), "Before\nQuoted\nlines\nAfter\n");
    assert_eq!(e.sel, Selection::caret(at(&e, "Quoted")));
    assert_eq!(kinds(&e), ["paragraph"]);
    e.undo();
    assert_eq!(e.text(), text, "both fences come back in one step");
    let nested = "#+begin_quote\n#+begin_center\nx\n#+end_center\n#+end_quote\n";
    let mut e = TextEditor::new(nested);
    e.set_selection(Selection::caret(at(&e, "#+begin_center")));
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(
        e.text(),
        "#+begin_center\nx\n#+end_center\n",
        "the outer pair"
    );
    let mut e = TextEditor::new("#+begin_quote\n[!note] Look\n#+end_quote");
    e.set_selection(Selection::caret(at(&e, "[!note]")));
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(
        e.text(),
        "[!note] Look\n",
        "a callout too, at the end of the note"
    );
}

#[test]
fn backspace_elsewhere_in_a_quote_edits_the_text() {
    let mut e = TextEditor::new("#+begin_quote\nQuoted\nlines\n#+end_quote\n");
    e.set_selection(Selection::caret(at(&e, "lines")));
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.text(), "#+begin_quote\nQuotedlines\n#+end_quote\n");
    assert_eq!(kinds(&e), ["begin", "paragraph", "end"]);
}

#[test]
fn a_code_block_follows_its_fences() {
    let mut e = TextEditor::new("#+begin_src sh\nls\n#+end_src\n");
    let lang = |e: &TextEditor| match &e.note.doc().blocks[0].kind {
        BlockKind::Verbatim(v) => v.language().map(str::to_owned),
        other => panic!("{other:?}"),
    };
    assert_eq!(lang(&e).as_deref(), Some("sh"));
    let sh = at(&e, "sh");
    e.set_selection(Selection {
        anchor: sh,
        head: sh + 2,
    });
    e.type_text("python :results output");
    assert_eq!(lang(&e).as_deref(), Some("python"));
    let mut e2 = TextEditor::new(e.text());
    e2.set_selection(Selection {
        anchor: at(&e2, "\n#+end_src"),
        head: e2.text().len() - 1,
    });
    e2.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(
        kinds(&e2),
        ["paragraph"],
        "an open fence is text: {:?}",
        e2.text()
    );
    e2.type_text("\n#+END_SRC");
    assert_eq!(
        kinds(&e2),
        ["verbatim"],
        "a closing fence in any case closes it"
    );
    e.set_selection(Selection {
        anchor: 0,
        head: at(&e, "ls"),
    });
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.text(), "ls\n#+end_src\n");
    let left = kinds(&e);
    assert!(
        left.iter().all(|k| *k == "paragraph"),
        "without its opening line the code is text: {left:?}"
    );
}

#[test]
fn deleting_the_title_or_a_setting_takes_only_that_line() {
    let text = "#+title: Notes\n#+author: me\n#+filetags: :a:\n\nBody\n";
    let mut e = TextEditor::new(text);
    assert_eq!(kinds(&e), ["title", "keyword", "keyword", "paragraph"]);
    e.set_selection(Selection {
        anchor: 0,
        head: at(&e, "#+author"),
    });
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.text(), "#+author: me\n#+filetags: :a:\n\nBody\n");
    assert_eq!(
        kinds(&e),
        ["keyword", "keyword", "paragraph"],
        "no title, none made up"
    );
    e.set_selection(Selection {
        anchor: 0,
        head: at(&e, "#+filetags"),
    });
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.text(), "#+filetags: :a:\n\nBody\n");
    let mut e = TextEditor::new(text);
    let value = at(&e, "Notes");
    e.set_selection(Selection {
        anchor: value,
        head: value + "Notes".len(),
    });
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(
        e.text(),
        "#+title: \n#+author: me\n#+filetags: :a:\n\nBody\n"
    );
    assert_eq!(
        kinds(&e)[0],
        "title",
        "an empty title is still the title line"
    );
}
