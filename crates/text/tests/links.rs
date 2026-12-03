//! Ctrl+K and `[[` completion write links that Org reads as the links they mean.
use org_text::{LinkEdit, Selection, TextEditor};
use std::path::Path;

/// An editor on `text` with `selected` selected.
fn selecting(text: &str, selected: &str) -> TextEditor {
    let mut e = TextEditor::new(text);
    let start = text.find(selected).unwrap();
    e.set_selection(Selection {
        anchor: start,
        head: start + selected.len(),
    });
    e
}

#[test]
fn a_selection_in_a_label_retargets_its_link() {
    for selected in ["manual", "anu", "[[id:old][manual]]"] {
        let mut e = selecting("Read the [[id:old][manual]] now.\n", selected);
        e.set_link("id:new");
        assert_eq!(e.text(), "Read the [[id:new][manual]] now.\n", "{selected}");
    }
}

#[test]
fn a_selection_over_link_syntax_is_refused() {
    let text = "Read the [[id:old][manual]] now, [[id:b][b]].\n";
    for selected in [
        "the [[id:old][man",
        "manual]] now",
        "[[id:old]",
        "the [[id:old][manual]]",
        "manual]] now, [[id:b][b",
    ] {
        let mut e = selecting(text, selected);
        assert!(e.link_edit().is_none(), "{selected}");
        e.set_link("id:new");
        assert_eq!(e.text(), text, "{selected}");
    }
    let mut e = selecting(text, "now");
    assert!(matches!(e.link_edit(), Some(LinkEdit::Wrap(_))));
    e.set_link("id:now");
    assert!(e.text().contains("[[id:now][now]]"));
}

/// Labels Org writes with no `]]` left; it leaves one in a run of three, as in `a]]]b`.
const LABELS: [&str; 6] = ["Plans", "Plans [Q4]", "a]]b", "[x]", "a]", "]]"];

#[test]
fn a_label_with_brackets_reads_back_as_the_label() {
    for label in LABELS {
        let mut e = TextEditor::new("\n");
        e.insert_link(0..0, "id:x", label);
        let link = e
            .link_at(1)
            .unwrap_or_else(|| panic!("{label}: no link in {:?}", e.text()));
        assert_eq!(link.range, 0..e.text().len() - 1, "{label}");
        assert_eq!(link.target, "id:x");
        let shown = e.text()[link.label.unwrap()].replace('\u{200B}', "");
        assert_eq!(shown, label);
    }
}

#[test]
fn every_short_label_reads_back_as_one_link_with_that_label() {
    let alphabet = ['a', ']', '[', ' '];
    let mut labels = vec![String::new()];
    for _ in 0..5 {
        let longer: Vec<String> = labels
            .iter()
            .flat_map(|l| alphabet.iter().map(move |c| format!("{l}{c}")))
            .collect();
        labels.extend(longer);
    }
    labels.sort();
    labels.dedup();
    for label in labels.iter().filter(|l| !l.is_empty()) {
        let mut e = TextEditor::new("\n");
        e.insert_link(0..0, "id:x", label);
        let written = e.text()[..e.text().len() - 1].to_owned();
        assert!(!written[2..written.len() - 2].contains("]]"), "{written:?}");
        let link = e
            .link_at(1)
            .unwrap_or_else(|| panic!("{label:?}: no link in {written:?}"));
        assert_eq!(link.range, 0..written.len(), "{label:?} as {written:?}");
        assert_eq!(link.target, "id:x");
        let shown = e.text()[link.label.unwrap()].replace('\u{200B}', "");
        assert_eq!(&shown, label, "{written:?}");
    }
}

#[test]
fn a_label_is_written_as_org_link_make_string_writes_it() {
    let emacs = match testkit::emacs::Emacs::find() {
        Ok(e) => e,
        Err(why) => return testkit::skipped("org-link-make-string", &why),
    };
    let docs: Vec<String> = LABELS.iter().map(|l| format!("id:x\n{l}")).collect();
    let docs: Vec<&str> = docs.iter().map(String::as_str).collect();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/link.el");
    let (_, theirs) = emacs.run(&script, &docs);
    for (label, org) in LABELS.iter().zip(theirs) {
        let mut e = TextEditor::new("");
        e.insert_link(0..0, "id:x", label);
        assert_eq!(e.text(), org, "{label}");
    }
}

/// The link at `needle` in `e`'s text: its source and its target as read.
fn link_at(e: &TextEditor, needle: &str) -> (String, String) {
    let link = e
        .link_at(e.text().find(needle).unwrap() + 1)
        .expect("a link");
    (e.text()[link.range].to_owned(), link.target)
}

#[test]
fn a_plain_address_retargeted_to_what_a_plain_link_cannot_hold_becomes_a_bracket_link() {
    let text = "See https://x.org/a now.\n";
    for (target, title, written) in [
        ("https://y.org/b", None, "https://y.org/b"),
        (
            "file:Trip plans.org",
            Some("Trip plans"),
            "[[file:Trip plans.org][Trip plans]]",
        ),
        ("file:a[1].org", None, "file:a[1].org"),
        (
            "file:a [1].org",
            None,
            "[[file:a \\[1\\].org][https://x.org/a]]",
        ),
        ("id:abc", Some("Trip"), "[[id:abc][Trip]]"),
    ] {
        let mut e = selecting(text, "x.org");
        e.set_selection(Selection::caret(e.sel.anchor));
        let draft = e.link_draft().expect("a link to change");
        assert!(e.apply_link(&draft, target, title));
        assert_eq!(e.text(), format!("See {written} now.\n"), "{target}");
        assert_eq!(
            link_at(&e, &written[..3.min(written.len())]).1,
            target,
            "reads back"
        );
    }
}

#[test]
fn a_bracket_links_target_is_escaped_and_reads_back_as_written() {
    for target in ["file:a b.org", "file:a[1].org", "id:x]y", "file:c:\\dir\\"] {
        let mut e = selecting("Read [[id:old][the plan]] now.\n", "plan");
        e.set_link(target);
        assert_eq!(link_at(&e, "[[").1, target, "{:?}", e.text());
        assert!(e.text().contains("][the plan]]"), "{:?}", e.text());
    }
}

#[test]
fn a_draft_changes_nothing_once_the_text_under_it_changed() {
    let mut e = selecting("Read [[id:old][the plan]] now.\n", "plan");
    let draft = e.link_draft().unwrap();
    e.remove_link();
    let after = e.text().to_owned();
    assert!(!e.apply_link(&draft, "id:new", None));
    assert_eq!(e.text(), after);
}

#[test]
fn a_draft_does_not_follow_identical_text_that_slides_into_its_place() {
    let text = "[[id:a][x]] [[id:a][x]] end\n";
    let mut e = TextEditor::new(text);
    e.set_selection(Selection::caret(9));
    let draft = e.link_draft().unwrap();
    e.set_selection(Selection {
        anchor: 0,
        head: 12,
    });
    e.type_text("");
    assert_eq!(
        e.text(),
        "[[id:a][x]] end\n",
        "the second link now stands where the first was"
    );
    assert!(!e.apply_link(&draft, "id:new", None));
    assert_eq!(e.text(), "[[id:a][x]] end\n");
}
