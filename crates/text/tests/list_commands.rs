//! Tab and Shift+Tab on list items keep the selection on the text it was on.
use org_text::{Selection, TextEditor};

/// An editor on `text` selecting from the start of `from` to the start of `to`.
fn selecting(text: &str, from: &str, to: &str) -> TextEditor {
    let mut e = TextEditor::new(text);
    e.set_selection(Selection {
        anchor: text.find(from).unwrap(),
        head: text.find(to).unwrap(),
    });
    e
}

#[test]
fn shift_tab_and_tab_over_items_keep_the_selection_on_its_text() {
    for (text, outdent, after) in [
        ("  - one\n  - €\n", true, "- one\n- €\n"),
        ("    - one\n  - €\n", true, "  - one\n- €\n"),
        ("- one\n- €\n", false, "  - one\n  - €\n"),
    ] {
        let mut e = selecting(text, "one", "€");
        assert!(e.indent_items(outdent));
        assert_eq!(e.text(), after);
        let r = e.sel.range();
        assert_eq!(
            (r.start, r.end),
            (after.find("one").unwrap(), after.find('€').unwrap()),
            "{text:?}"
        );
        e.type_text("x");
        assert!(e.text().contains("x€"), "{:?}", e.text());
    }
}

#[test]
fn tab_over_several_items_is_one_undo_step() {
    let text = "- one\n- two\n  more\n";
    let mut e = selecting(text, "one", "more");
    assert!(e.indent_items(false));
    assert_eq!(e.text(), "  - one\n  - two\n    more\n");
    e.undo();
    assert_eq!(e.text(), text);
}

#[test]
fn commands_on_a_blank_line_below_an_item_leave_it_alone() {
    let text = "- [ ] milk\n\n";
    let blank = "- [ ] milk\n".len();
    let mut e = TextEditor::new(text);
    e.set_selection(Selection::caret(blank));
    assert!(!e.toggle_checkbox_at_caret());
    assert!(!e.indent_items(false));
    assert!(!e.indent_items(true));
    assert_eq!(e.text(), text);

    let text = "\n- one\n- two\n\n";
    let mut e = TextEditor::new(text);
    e.set_selection(Selection {
        anchor: 0,
        head: text.len(),
    });
    assert!(e.indent_items(false));
    assert_eq!(e.text(), "\n  - one\n  - two\n\n");
}
