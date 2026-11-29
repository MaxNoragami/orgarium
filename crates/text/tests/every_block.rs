//! The hard rule: the arrows go through every block, and every block can be edited and deleted as its text.
use org_text::{Dir, Selection, TextEditor, Unit};

/// One of each kind of block, between paragraphs.
const NOTE: &str = "\
#+title: Kinds
#+author: me
* TODO Heading :tag:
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
- [ ] item
  1. nested
#+begin_quote
Quoted.
#+end_quote
#+begin_src rust
fn main() {}
#+end_src
: fixed width
[fn:1] A footnote.
-----
After.
";

/// Each block's lines in `NOTE`.
fn blocks() -> Vec<std::ops::Range<usize>> {
    let e = TextEditor::new(NOTE);
    e.note.blocks().map(|(_, _, r)| r).collect()
}

#[test]
fn left_from_the_end_stops_in_every_block_and_changes_nothing() {
    let mut e = TextEditor::new(NOTE);
    e.set_selection(Selection::caret(NOTE.len()));
    let mut visited = Vec::new();
    loop {
        visited.push(e.sel.head);
        e.move_caret(Dir::Back, Unit::Grapheme, false);
        if e.sel.head == *visited.last().unwrap() {
            break;
        }
    }
    assert_eq!(e.text(), NOTE);
    for lines in blocks() {
        assert!(
            visited
                .iter()
                .any(|at| lines.contains(at) || *at == lines.end),
            "the caret never stops in {:?}",
            &NOTE[lines]
        );
    }
}

#[test]
fn every_block_takes_a_letter_and_goes_when_its_text_is_deleted() {
    for lines in blocks() {
        let what = &NOTE[lines.clone()];
        let mut e = TextEditor::new(NOTE);
        e.set_selection(Selection::caret(lines.end));
        e.type_text("z");
        let edited = format!("{}z{}", &NOTE[..lines.end], &NOTE[lines.end..]);
        assert_eq!(e.text(), edited, "a letter at the end of {what:?}");
        let mut e = TextEditor::new(NOTE);
        e.set_selection(Selection {
            anchor: lines.start,
            head: lines.end,
        });
        e.delete(Dir::Back, Unit::Grapheme);
        let deleted = format!("{}{}", &NOTE[..lines.start], &NOTE[lines.end..]);
        assert_eq!(e.text(), deleted, "deleting {what:?}");
    }
}
