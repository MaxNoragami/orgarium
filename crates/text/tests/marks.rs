//! Emphasis mark edges: typing at outer edges stays inside when Org border
//! rules would break the mark outside, and deleting the last character inside
//! a mark or empty delimiter pair removes the delimiters cleanly.
use org_syntax::spans::{Span, SpanKind, spans};
use org_text::{Dir, Selection, TextEditor, Unit};

const ALL_MARKS: [char; 6] = ['*', '/', '_', '+', '~', '='];
/// Org's emphasis border characters (`org-element.el`).
const ORG_PRE: &str = "-('\"{";
const ORG_POST: &str = "-.,;:!?'\")}\\[";

fn emphasis_bodies(text: &str) -> Vec<(char, String)> {
    let mut out = Vec::new();
    fn walk(found: Vec<Span>, text: &str, out: &mut Vec<(char, String)>) {
        for sp in found {
            if let SpanKind::Mark {
                kind,
                inner,
                children,
            } = sp.kind
            {
                if let Some(d) = kind.delimiter() {
                    out.push((d, text[inner].to_owned()));
                }
                walk(children, text, out);
            }
        }
    }
    walk(spans(text), text, &mut out);
    out
}

#[test]
fn typing_at_outer_edges_extends_all_mark_kinds_as_one_undo_step() {
    for d in ALL_MARKS {
        let org = format!("A {d}bold{d} word\n");
        let mut e = TextEditor::new(&org);
        e.set_selection(Selection::caret(8));
        e.type_text("e");
        e.type_text("r");
        assert_eq!(e.text(), format!("A {d}bolder{d} word\n"), "{d} close");
        assert_eq!(e.sel, Selection::caret(9));
        assert_eq!(emphasis_bodies(e.text()), vec![(d, "bolder".into())]);
        assert!(e.undo());
        assert_eq!(e.text(), org, "{d} close undo");
        assert_eq!(e.sel, Selection::caret(8));
        assert!(e.redo());
        assert_eq!(e.text(), format!("A {d}bolder{d} word\n"), "{d} close redo");

        let mut e = TextEditor::new(&org);
        e.set_selection(Selection::caret(2));
        e.type_text("u");
        e.type_text("n");
        assert_eq!(e.text(), format!("A {d}unbold{d} word\n"), "{d} open");
        assert_eq!(e.sel, Selection::caret(5));
        assert_eq!(emphasis_bodies(e.text()), vec![(d, "unbold".into())]);
        assert!(e.undo());
        assert_eq!(e.text(), org, "{d} open undo");
        assert_eq!(e.sel, Selection::caret(2));

        let bare = format!("{d}bold{d}");
        let mut e = TextEditor::new(&bare);
        e.set_selection(Selection::caret(bare.len()));
        e.type_text("s");
        assert_eq!(e.text(), format!("{d}bolds{d}"), "{d} at EOF");
        e.set_selection(Selection::caret(0));
        e.type_text("re");
        assert_eq!(e.text(), format!("{d}rebolds{d}"), "{d} at BOF");
    }
}

#[test]
fn spaces_and_org_border_punctuation_stay_outside_without_breaking_marks() {
    for d in ALL_MARKS {
        let org = format!("A {d}bold{d} word\n");
        for s in [" ", "\t", "\u{200B}", "\n", " next", ". Next"] {
            let mut e = TextEditor::new(&org);
            e.set_selection(Selection::caret(8));
            e.type_text(s);
            assert_eq!(
                e.text(),
                format!("A {d}bold{d}{s} word\n"),
                "{d} close {s:?}"
            );
            assert_eq!(
                emphasis_bodies(e.text()),
                vec![(d, "bold".into())],
                "{d} close {s:?} keeps Org mark"
            );
        }
        for c in ORG_POST.chars() {
            let mut e = TextEditor::new(&org);
            e.set_selection(Selection::caret(8));
            e.type_text(&c.to_string());
            assert_eq!(
                e.text(),
                format!("A {d}bold{d}{c} word\n"),
                "{d} post {c:?}"
            );
            assert_eq!(
                emphasis_bodies(e.text()),
                vec![(d, "bold".into())],
                "{d} post {c:?} keeps Org mark"
            );
        }
        for s in [" ", "\t", "\u{200B}", "\n", "very ", "see ("] {
            let mut e = TextEditor::new(&org);
            e.set_selection(Selection::caret(2));
            e.type_text(s);
            assert_eq!(
                e.text(),
                format!("A {s}{d}bold{d} word\n"),
                "{d} open {s:?}"
            );
            assert_eq!(
                emphasis_bodies(e.text()),
                vec![(d, "bold".into())],
                "{d} open {s:?} keeps Org mark"
            );
        }
        for c in ORG_PRE.chars() {
            let mut e = TextEditor::new(&org);
            e.set_selection(Selection::caret(2));
            e.type_text(&c.to_string());
            assert_eq!(e.text(), format!("A {c}{d}bold{d} word\n"), "{d} pre {c:?}");
            assert_eq!(
                emphasis_bodies(e.text()),
                vec![(d, "bold".into())],
                "{d} pre {c:?} keeps Org mark"
            );
        }
    }
}

#[test]
fn non_border_characters_at_outer_edges_extend_marks_and_stay_valid_org() {
    for d in ALL_MARKS {
        let org = format!("A {d}bold{d} word\n");
        for s in ["(", "@", "é", "字"] {
            let mut e = TextEditor::new(&org);
            e.set_selection(Selection::caret(8));
            e.type_text(s);
            assert_eq!(
                e.text(),
                format!("A {d}bold{s}{d} word\n"),
                "{d} non-post {s:?}"
            );
            assert_eq!(emphasis_bodies(e.text()), vec![(d, format!("bold{s}"))]);
        }
        for s in [".", "@", "é", "字"] {
            let mut e = TextEditor::new(&org);
            e.set_selection(Selection::caret(2));
            e.type_text(s);
            assert_eq!(
                e.text(),
                format!("A {d}{s}bold{d} word\n"),
                "{d} non-pre {s:?}"
            );
            assert_eq!(emphasis_bodies(e.text()), vec![(d, format!("{s}bold"))]);
        }
    }
}

#[test]
fn typing_manual_delimiters_does_not_mangle_paths_or_identifiers() {
    for word in ["/usr/bin/env", "_foo_bar"] {
        let mut e = TextEditor::new("");
        for ch in word.chars() {
            e.type_text(&ch.to_string());
        }
        assert_eq!(e.text(), word);
    }
    let mut e = TextEditor::new("Check /usr/ now\n");
    e.set_selection(Selection::caret(11));
    e.type_text("s");
    assert_eq!(e.text(), "Check /usrs/ now\n");
}

#[test]
fn nested_marks_links_blocks_and_code_respect_boundaries() {
    let mut e = TextEditor::new("A */bold/* word\n");
    e.set_selection(Selection::caret(10));
    e.type_text("er");
    assert_eq!(e.text(), "A */bolder/* word\n");
    e.set_selection(Selection::caret(2));
    e.type_text("un");
    assert_eq!(e.text(), "A */unbolder/* word\n");
    assert_eq!(
        emphasis_bodies(e.text()),
        vec![('*', "/unbolder/".into()), ('/', "unbolder".into())]
    );

    let mut e = TextEditor::new("See [[id:1][*bold*]] now\n");
    e.set_selection(Selection::caret(18));
    e.type_text("er");
    assert_eq!(e.text(), "See [[id:1][*bolder*]] now\n");
    assert!(e.link_at(10).is_some());

    let mut e = TextEditor::new("See *[[id:1][site]]* now\n");
    e.set_selection(Selection::caret(20));
    e.type_text("s");
    assert_eq!(e.text(), "See *[[id:1][site]]s* now\n");
    assert!(e.link_at(10).is_some());

    let mut e = TextEditor::new("#+title: A ~fn~\n* Title *bold* :tag:\n- Item /it/\n");
    let after_fn = e.text().find('\n').unwrap();
    e.set_selection(Selection::caret(after_fn));
    e.type_text("2");
    assert!(e.text().starts_with("#+title: A ~fn2~\n"));
    let after_bold = e.text().find(" :tag:").unwrap();
    e.set_selection(Selection::caret(after_bold));
    e.type_text("er");
    assert!(e.text().contains("* Title *bolder* :tag:\n"));
    let after_it = e.text().len() - 1;
    e.set_selection(Selection::caret(after_it));
    e.type_text("s");
    assert!(e.text().ends_with("- Item /its/\n"));

    let code = "#+begin_src rust\nlet x = *ptr*;\n#+end_src\n";
    let mut e = TextEditor::new(code);
    let at = code.find(';').unwrap();
    e.set_selection(Selection::caret(at));
    e.type_text("2");
    assert_eq!(e.text(), "#+begin_src rust\nlet x = *ptr*2;\n#+end_src\n");
}

#[test]
fn deleting_last_character_in_a_mark_removes_delimiters() {
    for d in ALL_MARKS {
        let one = format!("A {d}x{d} word\n");
        let mut e = TextEditor::new(&one);
        e.set_selection(Selection::caret(4));
        e.delete(Dir::Back, Unit::Grapheme);
        assert_eq!(e.text(), "A  word\n", "{d} backspace last char");
        assert_eq!(e.sel, Selection::caret(2));
        assert!(e.undo());
        assert_eq!(e.text(), one, "{d} undo restores mark");

        let mut e = TextEditor::new(&one);
        e.set_selection(Selection::caret(3));
        e.delete(Dir::Forward, Unit::Grapheme);
        assert_eq!(e.text(), "A  word\n", "{d} delete last char");
        assert_eq!(e.sel, Selection::caret(2));

        let two = format!("A {d}ab{d} word\n");
        let mut e = TextEditor::new(&two);
        e.set_selection(Selection::caret(5));
        e.delete(Dir::Back, Unit::Grapheme);
        assert_eq!(e.text(), format!("A {d}a{d} word\n"));
        e.delete(Dir::Back, Unit::Grapheme);
        assert_eq!(e.text(), "A  word\n");

        let word = format!("A {d}bold{d} word\n");
        let mut e = TextEditor::new(&word);
        e.set_selection(Selection::caret(7));
        e.delete(Dir::Back, Unit::Word);
        assert_eq!(e.text(), "A  word\n", "{d} word backspace");

        let mut e = TextEditor::new(&word);
        e.set_selection(Selection::caret(3));
        e.delete(Dir::Forward, Unit::Word);
        assert_eq!(e.text(), "A  word\n", "{d} word delete");

        let mut e = TextEditor::new(&word);
        e.set_selection(Selection { anchor: 3, head: 7 });
        e.delete(Dir::Back, Unit::Grapheme);
        assert_eq!(e.text(), "A  word\n", "{d} delete selected body");

        let mut e = TextEditor::new(&word);
        e.set_selection(Selection { anchor: 3, head: 7 });
        e.type_text("new");
        assert_eq!(
            e.text(),
            format!("A {d}new{d} word\n"),
            "{d} type over body"
        );

        let emoji = format!("A {d}😀{d} word\n");
        let mut e = TextEditor::new(&emoji);
        e.set_selection(Selection::caret(3 + "😀".len()));
        e.delete(Dir::Back, Unit::Grapheme);
        assert_eq!(e.text(), "A  word\n", "{d} multi-byte grapheme");
    }
}

#[test]
fn deleting_empty_pairs_nested_marks_and_links_composes_cleanly() {
    for d in ALL_MARKS {
        let mut e = TextEditor::new("Say \n");
        e.set_selection(Selection::caret(4));
        e.toggle_mark(d);
        e.delete(Dir::Back, Unit::Grapheme);
        assert_eq!(e.text(), "Say \n", "{d} backspace empty pair");
        assert_eq!(e.sel, Selection::caret(4));

        e.toggle_mark(d);
        e.delete(Dir::Forward, Unit::Grapheme);
        assert_eq!(e.text(), "Say \n", "{d} delete empty pair");
        assert_eq!(e.sel, Selection::caret(4));

        e.toggle_mark(d);
        e.type_text("x");
        e.delete(Dir::Back, Unit::Grapheme);
        assert_eq!(e.text(), "Say \n", "{d} pair -> char -> backspace");
        assert_eq!(e.sel, Selection::caret(4));
    }

    let mut e = TextEditor::new("A */a/* word\n");
    e.set_selection(Selection::caret(5));
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.text(), "A  word\n", "nested empty marks both go");

    let mut e = TextEditor::new("A *hi /a/* word\n");
    e.set_selection(Selection::caret(8));
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.text(), "A *hi * word\n", "only inner empty mark goes");

    let mut e = TextEditor::new("See [[id:1][*a*]] now\n");
    e.set_selection(Selection::caret(14));
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(
        e.text(),
        "See  now\n",
        "emptying sole mark in link removes link"
    );

    let mut e = TextEditor::new("See [[id:1][hi *a*]] now\n");
    e.set_selection(Selection::caret(17));
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.text(), "See [[id:1][hi ]] now\n");

    let mut e = TextEditor::new("#+begin_src text\n*a*\n#+end_src\n");
    e.set_selection(Selection::caret(19));
    e.delete(Dir::Back, Unit::Grapheme);
    assert_eq!(e.text(), "#+begin_src text\n**\n#+end_src\n");
}
