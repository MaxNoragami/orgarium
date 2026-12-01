//! Links and dates open as their Org text while the caret is in them: the caret moves through them like text, and Backspace and Delete at their edges never leave half a link.
use org_text::{Dir, Note, Reveal, Selection, TextEditor, Unit, Widget};
use std::ops::Range;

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

/// Each link's range in `e`'s text, plain addresses left out.
fn extents(e: &TextEditor) -> Vec<Range<usize>> {
    let text = e.text();
    let mut out: Vec<_> = (0..=text.len())
        .filter(|&i| text.is_char_boundary(i))
        .filter_map(|i| e.link_at(i).filter(|l| !l.plain).map(|l| l.range))
        .collect();
    out.sort_by_key(|r| (r.start, r.end));
    out.dedup();
    out
}

#[test]
fn backspace_after_an_escaped_bracket_keeps_the_link_whole() {
    let text = "a [[id:q4][Plans [Q4]\u{200B}]] b\n";
    let end = at(text, " b");
    let (t, _) = deleting(text, end, "<");
    assert_eq!(
        t, "a [[id:q4][Plans [Q4]] b\n",
        "the bracket and its escape go together"
    );
    let e = TextEditor::new(&t);
    assert_eq!(extents(&e), vec![2..t.len() - 3]);
}

/// The links of `before` as they should stand after `removed` is cut out of the text: those inside it gone whole, the others moved; none when a link would lose a start or an end.
fn moved(
    before: &[Range<usize>],
    removed: Range<usize>,
    added: usize,
) -> Option<Vec<Range<usize>>> {
    let n = removed.len();
    let at = |x: usize| match x {
        x if x <= removed.start => Some(x),
        x if x >= removed.end => Some(x - n + added),
        _ => None,
    };
    (before.iter())
        .filter(|r| !(removed.start <= r.start && r.end <= removed.end))
        .map(|r| Some(at(r.start)?..at(r.end)?))
        .collect()
}

/// Whether `after` is `text` with one range replaced such that the links `before` stand as `got`: moved, or gone whole, none cut.
fn replaced_keeping(
    text: &str,
    after: &str,
    before: &[Range<usize>],
    got: &[Range<usize>],
) -> bool {
    if text == after {
        return before == got;
    }
    if after.len() < text.len() {
        let n = text.len() - after.len();
        let cut = (0..=after.len()).filter(|&p| {
            text.is_char_boundary(p)
                && text.is_char_boundary(p + n)
                && text[..p] == after[..p]
                && text[p + n..] == after[p..]
        });
        if cut
            .into_iter()
            .any(|p| moved(before, p..p + n, 0).as_deref() == Some(got))
        {
            return true;
        }
    }
    let (a, b) = (text.as_bytes(), after.as_bytes());
    let prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let most = a.len().min(b.len());
    (prefix.saturating_sub(8)..=prefix).any(|p| {
        (suffix.saturating_sub(8)..=suffix).any(|q| {
            p + q <= most && moved(before, p..a.len() - q, b.len() - q - p).as_deref() == Some(got)
        })
    })
}

/// A line of one to three links, with labels and targets that need escapes, and brackets around them.
fn linked_line(rng: &mut testkit::Rng) -> String {
    let labels = [
        "a]b",
        "x]]y",
        "[Q4]",
        "]",
        "a\\",
        "*b*",
        "two words",
        "a]\u{200B}]b",
    ];
    let targets = [
        "id:x",
        "https://e.org/a",
        "file:a b.org",
        "id:q",
        "file:a]b",
        "x\\",
    ];
    let mut text = String::new();
    for _ in 0..1 + rng.below(3) {
        let (t, l) = (
            targets[rng.below(targets.len())],
            labels[rng.below(labels.len())],
        );
        let mut e = TextEditor::new("\n");
        e.insert_link(0..0, t, if rng.one_in(4) { "" } else { l });
        text.push_str(["x ", "", "[", "] "][rng.below(4)]);
        text.push_str(e.text().trim_end());
    }
    text + " end\n"
}

/// `keys` from `from` in `text`: `<` and `>` Backspace and Delete, `{` and `}` by a word.
fn pressing(text: &str, from: usize, keys: &str) -> String {
    let mut e = TextEditor::new(text);
    e.set_selection(Selection::caret(from));
    for k in keys.chars() {
        let (dir, unit) = match k {
            '<' => (Dir::Back, Unit::Grapheme),
            '>' => (Dir::Forward, Unit::Grapheme),
            '{' => (Dir::Back, Unit::Word),
            _ => (Dir::Forward, Unit::Word),
        };
        e.delete(dir, unit);
    }
    e.text().to_owned()
}

#[test]
fn a_word_deleted_across_blocks_leaves_the_link_whole() {
    let text = "[[id:x][label]]\n\nNext\n";
    assert_eq!(
        pressing(text, at(text, "Next"), "{"),
        "[[id:x][label]]Next\n"
    );
    let text = "Last [[id:x][word]]\n\n* Head\n";
    assert_eq!(
        pressing(text, at(text, "word]]") + 4, "}"),
        "Last [[id:x][word]]\n* Head\n"
    );
}

#[test]
fn an_escaped_bracket_in_a_target_goes_with_its_backslash() {
    let mut e = TextEditor::new("\n");
    e.insert_link(0..0, "file:a]", "");
    let text = e.text().to_owned();
    assert_eq!(text, "[[file:a\\]]]\n");
    assert_eq!(pressing(&text, text.len() - 1, "<"), "[[file:a]]\n");
    assert_eq!(pressing(&text, 2, ">"), "[[ile:a\\]]]\n");
}

/// One to three paragraphs or headings of links, apart by a blank line or none.
fn linked_note(rng: &mut testkit::Rng) -> String {
    let mut text = String::new();
    for n in 0..1 + rng.below(3) {
        if n > 0 {
            text.push_str(["\n", "\n\n", "\n* H "][rng.below(3)]);
        }
        text.push_str(linked_line(rng).trim_end());
    }
    text + "\n"
}

#[test]
fn no_delete_in_or_beside_a_link_moves_where_any_link_starts_or_ends_and_every_key_takes_something()
{
    let mut rng = testkit::Rng::new(11);
    for case in 0..testkit::cases(150) {
        let text = linked_note(&mut rng);
        let before = extents(&TextEditor::new(&text));
        for from in (0..text.len()).filter(|&i| text.is_char_boundary(i)) {
            for key in ["<", ">", "{", "}"] {
                let after = pressing(&text, from, key);
                let back = "<{".contains(key);
                let toward = if back { &text[..from] } else { &text[from..] };
                let mut reach: Vec<char> = toward.chars().collect();
                if back {
                    reach.reverse();
                }
                let syntax = reach.iter().take(8).all(|c| "[]\\\u{200B}".contains(*c));
                assert!(
                    after != text || syntax,
                    "case {case}: {key} at {from} in {text:?} takes nothing"
                );
                let got = extents(&TextEditor::new(&after));
                assert!(
                    replaced_keeping(&text, &after, &before, &got),
                    "case {case}: {key} at {from} in {text:?} gives {after:?}: {got:?}"
                );
            }
        }
    }
}

#[test]
fn a_closed_widget_maps_its_offsets_in_order_and_back() {
    let text = "a [[id:abc]] b [[https://x.org/p]] <2026-11-28 Sat> c\n";
    let note = Note::new(text);
    let label = |w: &Widget| match w {
        Widget::Object(org_model::AtomKind::Link(t)) => t.trim_start_matches("id:").to_owned(),
        _ => "DATE".to_owned(),
    };
    let shown = note.shown(0, &Reveal::new(), &label);
    let at: Vec<usize> = (0..text.len()).map(|o| shown.to_shown(o)).collect();
    assert!(at.windows(2).all(|w| w[0] <= w[1]), "in order: {at:?}");
    let pill = shown.text.find("DATE").unwrap();
    for d in (0..=shown.text.len()).filter(|d| !(pill < *d && *d < pill + 4)) {
        assert_eq!(shown.to_shown(shown.to_source(d)), d, "shown {d} and back");
    }
    let close = text.find("]] b").unwrap() + 1;
    assert_eq!(
        shown.to_shown(close),
        shown.to_shown(close + 1),
        "inside the brackets, at the end"
    );
}

#[test]
fn a_delete_in_a_paragraph_of_links_reads_its_links_once_and_checks_once() {
    let text = format!(
        "{} end\n",
        "a [[id:x][label]] b [[https://e.org][site]] ".repeat(20)
    );
    for (from, key) in [
        (at(&text, " end"), "<"),
        (at(&text, "label") + 2, "<"),
        (at(&text, "]] b"), ">"),
    ] {
        let before = org_text::link_scans();
        pressing(&text, from, key);
        let reads = org_text::link_scans() - before;
        assert!(reads <= 2, "{key} at {from}: {reads} reads");
    }
}

#[test]
fn a_letter_deleted_from_a_label_writes_the_label_again_with_the_escapes_it_needs() {
    let mut e = TextEditor::new("\n");
    e.insert_link(0..0, "id:q", "x]]y");
    let text = e.text().to_owned();
    assert_eq!(text, "[[id:q][x]\u{200B}]y]]\n");
    let y = at(&text, "y]]");
    let mut e = TextEditor::new(&text);
    e.set_selection(Selection::caret(y));
    e.delete(Dir::Forward, Unit::Grapheme);
    assert_eq!(
        e.text(),
        "[[id:q][x]\u{200B}]\u{200B}]]\n",
        "a label ending in ] gets its space"
    );
    assert_eq!(e.sel.head, at(e.text(), "]]\n"), "the caret ends the label");
    assert_eq!(extents(&e), vec![0..e.text().len() - 1]);
}

#[test]
fn a_line_break_in_a_target_is_one_stop_for_the_arrows() {
    let text = "See [[file:a\n    b][label]] here.\n";
    let mut e = TextEditor::new(text);
    let a = at(text, "a\n") + 1;
    e.set_selection(Selection::caret(a));
    e.move_caret(Dir::Forward, Unit::Grapheme, false);
    assert_eq!(
        e.sel.head,
        at(text, "b]"),
        "over the break and its indentation at once"
    );
    e.move_caret(Dir::Back, Unit::Grapheme, false);
    assert_eq!(e.sel.head, a);
}

#[test]
fn a_closed_link_with_escapes_maps_its_closing_brackets_to_its_end() {
    let text = "a [[file:a\\[1\\].org]] b\n";
    let note = Note::new(text);
    let shown = note.shown(0, &Reveal::new(), &|_| "a[1].org".to_owned());
    let at_: Vec<usize> = (0..text.len()).map(|o| shown.to_shown(o)).collect();
    assert!(at_.windows(2).all(|w| w[0] <= w[1]), "in order: {at_:?}");
    let close = at(text, "]] b") + 1;
    assert_eq!(
        shown.to_shown(close),
        shown.to_shown(close + 1),
        "between the brackets, at the end"
    );
}

#[test]
fn the_date_at_a_caret_between_two_is_the_one_it_starts() {
    let text = "On <2026-11-28 Sat><2026-11-29 Sun> now\n";
    let e = TextEditor::new(text);
    let second = at(text, "<2026-11-29");
    let (range, _) = e.date_at(second).expect("a date");
    assert_eq!(range.start, second, "the one it starts");
    let (range, _) = e.date_at(second - 3).expect("a date");
    assert_eq!(range.end, second, "inside the first");
    let (range, _) = e.date_at(at(text, " now")).expect("a date");
    assert_eq!(range.start, second, "the one it ends");
}
