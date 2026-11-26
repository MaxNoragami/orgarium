mod common;
use common::*;
use folio_doc::BlockKind;
use folio_edit::{Dir, Unit};

#[test]
fn typing_an_opening_line_makes_a_code_block() {
    let mut e = editor("");
    type_keys(&mut e, "#+begin_src python");
    e.enter();
    assert!(matches!(e.doc.blocks[0].kind, BlockKind::Verbatim(_)));
    type_keys(&mut e, "def f():");
    e.enter();
    type_keys(&mut e, "    return 1");
    e.enter();
    // The new line keeps the indentation; Org shortcuts do nothing here.
    type_keys(&mut e, "* not a heading");
    assert!(e.leave_code());
    type_keys(&mut e, "After");
    assert_eq!(
        e.org(),
        "#+begin_src python\ndef f():\n    return 1\n    * not a heading\n#+end_src\nAfter\n"
    );
}

#[test]
fn code_blocks_keep_their_case_tab_indents_and_backspace_removes_an_empty_one() {
    let mut e = editor("");
    type_keys(&mut e, "#+BEGIN_EXAMPLE");
    e.enter();
    e.indent(false);
    type_keys(&mut e, "x");
    assert_eq!(e.org(), "#+BEGIN_EXAMPLE\n    x\n#+END_EXAMPLE\n");
    e.indent(true);
    assert_eq!(e.org(), "#+BEGIN_EXAMPLE\nx\n#+END_EXAMPLE\n");
    e.delete(Dir::Back, Unit::Grapheme);
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.org(), "\n", "an empty block goes, leaving a paragraph");
}

#[test]
fn backspace_and_delete_do_not_join_text_into_code() {
    let mut e = editor("Before\n#+begin_src sh\nls\n#+end_src\nAfter\n");
    caret(&mut e, 2, 0);
    e.delete(Dir::Back, Unit::Grapheme);
    caret(&mut e, 1, 0);
    e.delete(Dir::Back, Unit::Grapheme);
    caret(&mut e, 0, 6);
    e.delete(Dir::Forward, Unit::Grapheme);
    assert_eq!(e.org(), "Before\n#+begin_src sh\nls\n#+end_src\nAfter\n");
}

/// Elements typed a line at a time become the element once complete.
#[test]
fn tables_drawers_and_environments_typed_line_by_line() {
    let cases: &[(&str, &[&str], &str, &str)] = &[
        (
            "",
            &["| a | b |", "|---+---|", "| 1 | 2 |"],
            "Table",
            "| a | b |\n|---+---|\n| 1 | 2 |\n",
        ),
        (
            "* H\n",
            &[":PROPERTIES:", ":ID: x1", ":END:"],
            "Drawer",
            "* H\n:PROPERTIES:\n:ID: x1\n:END:\n",
        ),
        (
            "",
            &["\\begin{align}", "a = b \\\\", "\\end{align}"],
            "Literal",
            "\\begin{align}\na = b \\\\\n\\end{align}\n",
        ),
        (
            "",
            &[
                "#+begin: dir-view :dir \"oop\"",
                "- [[id:A][Aggregation]]",
                "#+end:",
            ],
            "Literal",
            "#+begin: dir-view :dir \"oop\"\n- [[id:A][Aggregation]]\n#+end:\n",
        ),
    ];
    for (start, lines, kind, want) in cases {
        let mut e = editor(start);
        if !start.is_empty() {
            let end = e.len(0);
            caret(&mut e, 0, end);
            e.enter();
        }
        for (n, line) in lines.iter().enumerate() {
            if n > 0 {
                e.enter();
                // After a list line Enter makes another item; Enter on
                // the empty item leaves the list.
                if lines[n - 1].starts_with("- ") && !line.starts_with("- ") {
                    e.enter();
                }
            }
            type_keys(&mut e, line);
        }
        e.enter();
        let at = e.doc.blocks.len() - 2;
        assert_eq!(
            folio_play_kind(&e.doc.blocks[at]),
            *kind,
            "{lines:?} became {:?}",
            e.doc.blocks[at].kind
        );
        assert_eq!(e.org().trim_end(), want.trim_end(), "{lines:?}");
    }
}

fn folio_play_kind(b: &folio_doc::Block) -> String {
    format!("{:?}", b.kind)
        .split('(')
        .next()
        .unwrap_or("")
        .to_owned()
}

/// The opening line opens with ← or Backspace at the start of the code,
/// and is read back when the caret leaves.
#[test]
fn a_code_blocks_opening_line_can_be_edited() {
    let start = "Before\n#+begin_src python :session\nx = 1\n#+end_src\nAfter\n";
    // A new language.
    let mut e = editor(start);
    caret(&mut e, 1, 0);
    e.move_caret(Dir::Back, Unit::Grapheme, false);
    assert_eq!(e.rich(1).text, "#+begin_src python :session\nx = 1");
    assert_eq!(e.sel.head, folio_edit::Pos::new(1, 27), "end of the line");
    e.move_caret(Dir::Back, Unit::Word, false);
    e.move_caret(Dir::Back, Unit::Word, false);
    e.move_caret(Dir::Back, Unit::Word, false);
    select(&mut e, (1, 12), (1, 18));
    type_keys(&mut e, "rust");
    caret(&mut e, 2, 0);
    assert_eq!(
        e.org(),
        "Before\n#+begin_src rust :session\nx = 1\n#+end_src\nAfter\n"
    );
    // Another type of block, closed to match.
    let mut e = editor(start);
    caret(&mut e, 1, 0);
    e.delete(Dir::Back, Unit::Grapheme);
    select(&mut e, (1, 8), (1, 11));
    type_keys(&mut e, "example");
    e.enter();
    assert_eq!(
        e.sel.head,
        folio_edit::Pos::new(1, 0),
        "Enter goes on to the code"
    );
    caret(&mut e, 2, 0);
    assert_eq!(
        e.org(),
        "Before\n#+begin_example python :session\nx = 1\n#+end_example\nAfter\n"
    );
    // A quote: the lines become a quote.
    let mut e = editor(start);
    caret(&mut e, 1, 0);
    e.delete(Dir::Back, Unit::Grapheme);
    select(&mut e, (1, 0), (1, 27));
    type_keys(&mut e, "#+begin_quote");
    caret(&mut e, 2, 0);
    assert_eq!(
        e.org(),
        "Before\n#+begin_quote\nx = 1\n#+end_quote\nAfter\n"
    );
    // The line deleted: the code is text again.
    let mut e = editor(start);
    caret(&mut e, 1, 0);
    e.delete(Dir::Back, Unit::Grapheme);
    select(&mut e, (1, 0), (1, 28));
    e.delete(Dir::Back, Unit::Grapheme);
    caret(&mut e, 0, 0);
    assert_eq!(e.org(), "Before\nx = 1\nAfter\n");
}
