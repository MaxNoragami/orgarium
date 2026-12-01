//! Links and dates open as their Org text while the caret is in them: the caret moves through them like text, and Backspace and Delete at their edges never leave half a link.
use org_text::{Dir, Note, Reveal, Selection, TextEditor, Unit, Widget};

fn at(text: &str, needle: &str) -> usize {
    text.find(needle)
        .unwrap_or_else(|| panic!("{needle:?} in {text:?}"))
}

/// Every offset Right stops on from 0 to the end of `text`.
fn stops(text: &str) -> Vec<usize> {
    let mut e = TextEditor::new(text);
    let mut out = vec![0];
    while e.sel.head < text.len() {
        e.move_caret(Dir::Forward, Unit::Grapheme, false);
        out.push(e.sel.head);
    }
    out
}

#[test]
fn the_arrows_stop_on_every_character_of_links_and_dates() {
    for text in [
        "a [[https://x.org/p]] b\n",
        "a [[id:1][label]] b\n",
        "a <2026-11-28 Sat> b\n",
        "* H\nSCHEDULED: <2026-11-28 Sat>\n",
    ] {
        let all: Vec<usize> = (0..=text.len()).collect();
        assert_eq!(stops(text), all, "{text:?}");
        let mut e = TextEditor::new(text);
        e.set_selection(Selection::caret(text.len()));
        let mut back = vec![text.len()];
        while e.sel.head > 0 {
            e.move_caret(Dir::Back, Unit::Grapheme, false);
            back.push(e.sel.head);
        }
        back.reverse();
        assert_eq!(back, all, "Left in {text:?}");
    }
}

#[test]
fn the_caret_in_a_link_or_a_date_opens_it_and_away_closes_it() {
    let text = "a [[https://x.org]] b <2026-11-28 Sat> c\n";
    let note = Note::new(text);
    let label = |w: &Widget| match w {
        Widget::Date(_) => "DATE".to_owned(),
        Widget::Object(_) => "x.org".to_owned(),
        _ => String::new(),
    };
    let away = note.shown(0, &Reveal::new(), &label);
    assert_eq!(away.text, "a x.org b DATE c");
    for (needle, k) in [
        ("[[", 0),
        ("x.org", 2),
        ("]] b", 2),
        ("<2026", 3),
        ("> c", 1),
    ] {
        let open = note.shown(0, &note.reveal_at(at(text, needle) + k), &label);
        let one = if needle.starts_with('<') || needle.starts_with('>') {
            "a x.org b <2026-11-28 Sat> c"
        } else {
            "a [[https://x.org]] b DATE c"
        };
        assert_eq!(open.text, one, "caret at {needle:?}+{k}");
    }
}

#[test]
fn a_closed_link_without_a_label_maps_its_shown_target_to_its_text() {
    let text = "a [[id:abc]] b\n";
    let note = Note::new(text);
    let shown = note.shown(0, &Reveal::new(), &|_| "abc".to_owned());
    assert_eq!(shown.text, "a abc b");
    assert_eq!(
        shown.to_source(3),
        at(text, "bc]]"),
        "a click on b lands at b"
    );
    assert_eq!(shown.to_shown(at(text, "c]]")), 4);
    assert_eq!(shown.to_source(2), 2, "the start is the link's start");
}

/// `keys` Backspace (`<`) or Delete (`>`) presses from `from` in `text`.
fn deleting(text: &str, from: usize, keys: &str) -> (String, usize) {
    let mut e = TextEditor::new(text);
    e.set_selection(Selection::caret(from));
    for k in keys.chars() {
        let dir = if k == '<' { Dir::Back } else { Dir::Forward };
        e.delete(dir, Unit::Grapheme);
    }
    (e.text().to_owned(), e.sel.head)
}

#[test]
fn backspace_at_a_links_end_takes_its_label_and_never_a_bracket() {
    let text = "see [[id:1][abc]] now\n";
    let end = at(text, " now");
    let (t, caret) = deleting(text, end, "<");
    assert_eq!(t, "see [[id:1][ab]] now\n");
    assert_eq!(caret, at(&t, " now"), "the caret stays at the link's end");
    let (t, _) = deleting(text, end, "<<<");
    assert_eq!(t, "see  now\n", "the last letter takes the link");
    let (t, caret) = deleting(text, at(text, "[["), ">");
    assert_eq!(t, "see [[id:1][bc]] now\n");
    assert_eq!(
        caret,
        at(text, "[["),
        "Delete leaves the caret where it was"
    );
    let bare = "see [[https://x.org]] now\n";
    let (t, _) = deleting(bare, at(bare, " now"), "<");
    assert_eq!(t, "see [[https://x.or]] now\n");
    let mut e = TextEditor::new(text);
    e.set_selection(Selection::caret(end));
    e.delete(Dir::Back, Unit::Word);
    assert_eq!(e.text(), "see  now\n", "a word that is the whole label");
}

#[test]
fn backspace_at_a_dates_end_takes_the_date_whole() {
    let text = "on <2026-11-28 Sat> now\n";
    let (t, caret) = deleting(text, at(text, " now"), "<");
    assert_eq!((t.as_str(), caret), ("on  now\n", 3));
    let (t, _) = deleting(text, at(text, "<"), ">");
    assert_eq!(t, "on  now\n");
    let (t, _) = deleting(text, at(text, "Sat>") + 3, "<");
    assert_eq!(t, "on <2026-11-28 Sa> now\n", "inside, a character");
    let plan = "* H\nSCHEDULED: <2026-11-28 Sat>\n";
    let (t, _) = deleting(plan, plan.len() - 1, "<");
    assert_eq!(t, "* H\n\n");
}

#[test]
fn typing_inside_an_open_link_keeps_the_caret_where_it_typed() {
    let text = "see [[https://x.org][site]] now\n";
    for (needle, k) in [("x.org", 1), ("site", 2), ("site", 4)] {
        let mut e = TextEditor::new(text);
        let from = at(text, needle) + k;
        e.set_selection(Selection::caret(from));
        e.type_text("Z");
        assert_eq!(e.sel.head, from + 1, "{needle}+{k}");
        let link = e.link_at(e.sel.head).expect("still a link");
        assert!(link.range.contains(&from), "{:?}", e.text());
    }
}

#[test]
fn a_word_move_from_afar_takes_a_closed_link_whole_and_from_its_edge_goes_in() {
    let text = "see [[https://x.org]] now\n";
    let mut e = TextEditor::new(text);
    e.set_selection(Selection::caret(3));
    e.move_caret(Dir::Forward, Unit::Word, false);
    assert_eq!(e.sel.head, at(text, " now"), "one word");
    e.set_selection(Selection::caret(at(text, "[[")));
    e.move_caret(Dir::Forward, Unit::Word, false);
    assert_eq!(e.sel.head, at(text, "://"), "into its first word");
}

#[test]
fn a_double_click_on_an_open_link_takes_a_word_of_it() {
    let text = "see [[https://x.org/page]] now\n";
    let e = TextEditor::new(text);
    let page = at(text, "page") + 1;
    assert_eq!(&text[e.word_around(page..page + 1)], "page");
    let whole = at(text, "[[")..at(text, " now");
    assert_eq!(e.word_around(whole.clone()), whole, "a closed one whole");
}
