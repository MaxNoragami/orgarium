//! Constructs outside the notes corpus, plus writing edited structures.
use org_model::*;

const SAMPLE: &str = r#"#+title: Fixture
#+TODO: TODO NEXT(n) WAIT | DONE CANCELLED

* NEXT [#A] Plan the week [1/3] :work:@home:
SCHEDULED: <2025-01-06 Mon 09:00 ++1w> DEADLINE: <2025-01-10 Fri -2d>
:PROPERTIES:
:ID:       0F1E2D3C
:EFFORT:   1:30
:END:
:LOGBOOK:
- State "DONE"       from "TODO"       [2025-01-03 Fri 18:00]
CLOCK: [2025-01-03 Fri 09:00]--[2025-01-03 Fri 10:30] =>  1:30
:END:
- [ ] call *Ana* about =ticket-42=
- [X] book room
  continued on the next line
  1. nested [@3] item
  2. [-] partial
- term :: description
** CANCELLED Retreat
CLOSED: [2025-01-04 Sat 12:00]
<2025-02-01 Sat>--<2025-02-03 Mon>
* Habits
<2025-01-06 Mon .+2d/3d> and <%%(diary-float t 4 2)> and [2025-01-06 Mon 10:00-11:00]
Footnote ref[fn:1], math $a^2$, \(b\), $$c$$ and a [[https://example.org][/styled/ link]].
* :tagsonly:
*
#+begin_verse
  Roses are *red*
#+end_verse
#+begin_center
Centered
#+end_center
#+begin_note
Special block
#+end_note
CLOCK: [2025-01-03 Fri 09:00]--[2025-01-03 Fri 10:30] =>  1:30
%%(diary-anniversary 1 1 2000) Birthday
: fixed width
-----
[fn:1] The footnote.
"#;

fn headings(doc: &Document) -> Vec<&Heading> {
    doc.blocks
        .iter()
        .filter_map(|b| match &b.kind {
            BlockKind::Heading(h) => Some(h),
            _ => None,
        })
        .collect()
}

#[test]
fn sample_round_trips_exactly_and_canonically() {
    let doc = org_syntax::parse(SAMPLE);
    assert_eq!(org_syntax::write(&doc), SAMPLE);
    for block in &doc.blocks {
        let mut b = block.clone();
        b.forget_source();
        let one = Document {
            blocks: vec![b],
            final_newline: true,
            ..Document::default()
        };
        let written = org_syntax::write(&one);
        assert_eq!(
            &written,
            &format!("{}{}", block.source.as_deref().unwrap(), block.trailing)
        );
    }
}

#[test]
fn sample_structure() {
    let doc = org_syntax::parse(SAMPLE);
    let h = headings(&doc);
    assert_eq!(h[0].keyword.as_deref(), Some("NEXT"));
    assert_eq!(h[0].priority, Some('A'));
    assert_eq!(h[0].tags, ["work", "@home"]);
    assert_eq!(h[1].keyword.as_deref(), Some("CANCELLED"));
    assert_eq!(h[3].tags, ["tagsonly"]);
    let kinds: Vec<_> = doc
        .blocks
        .iter()
        .map(|b| match &b.kind {
            BlockKind::Planning(p) => format!("planning{}", p.items.len()),
            BlockKind::Drawer(d) if d.is_properties() => "props".into(),
            BlockKind::Drawer(d) => format!("drawer:{}", d.name),
            BlockKind::ListItem(i) => format!("item:{:?}", i.checkbox()),
            BlockKind::Literal(l) => format!("{:?}", l.kind),
            BlockKind::Begin(f) => format!("begin:{}", f.kind()),
            BlockKind::End(f) => format!("end:{}", f.kind()),
            BlockKind::Verbatim(v) => format!("verbatim:{}", v.kind()),
            k => format!("{k:?}").split('(').next().unwrap().to_owned(),
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "Title",
            "Keyword",
            "Heading",
            "planning2",
            "props",
            "drawer:LOGBOOK",
            "item:Some(' ')",
            "item:Some('X')",
            "item:None",
            "item:Some('-')",
            "item:None",
            "Heading",
            "planning1",
            "Paragraph",
            "Heading",
            "Paragraph",
            "Heading",
            "Paragraph",
            "verbatim:verse",
            "begin:center",
            "Paragraph",
            "end:center",
            "begin:note",
            "Paragraph",
            "end:note",
            "Clock",
            "Diary",
            "FixedWidth",
            "Rule",
            "Footnote",
        ]
    );
}

#[test]
fn timestamps_and_objects_parse() {
    let doc = org_syntax::parse(SAMPLE);
    let atoms: Vec<&AtomKind> = doc
        .blocks
        .iter()
        .filter_map(|b| match &b.kind {
            BlockKind::Paragraph(p) => Some(&p.text.atoms),
            _ => None,
        })
        .flatten()
        .map(|a| &a.kind)
        .collect();
    assert!(matches!(atoms[0], AtomKind::Timestamp(t) if matches!(t.when, When::Range(..))));
    let AtomKind::Timestamp(habit) = atoms[1] else {
        panic!()
    };
    let r = habit.repeater.unwrap();
    assert_eq!(
        (r.kind, r.value, r.deadline),
        (RepeatKind::Restart, 2, Some((3, Unit::Day)))
    );
    assert!(matches!(atoms[2], AtomKind::Timestamp(t) if matches!(t.when, When::Diary(_))));
    assert!(matches!(atoms[3], AtomKind::Timestamp(t) if !t.active));
    assert!(matches!(atoms[4], AtomKind::FootnoteRef(f) if f == "fn:1"));
    let delims: Vec<_> = atoms
        .iter()
        .filter_map(|a| match a {
            AtomKind::Math { delim, .. } => Some(*delim),
            _ => None,
        })
        .collect();
    assert_eq!(
        delims,
        [MathDelim::Dollar, MathDelim::Paren, MathDelim::DoubleDollar]
    );
}

#[test]
fn edited_marks_stay_well_nested() {
    // Bold over "ab cd", italic over "cd ef": crossing after an edit.
    let rich = Rich {
        text: "ab cd ef".into(),
        marks: vec![
            Mark {
                range: 0..5,
                kind: MarkKind::Bold,
            },
            Mark {
                range: 3..8,
                kind: MarkKind::Italic,
            },
        ],
        atoms: vec![],
    };
    let written = org_syntax::write_inline(&rich);
    // Org can't nest crossing marks; split italic, keep the space outside.
    assert_eq!(written, "*ab /cd/* /ef/");
    let back = org_syntax::parse_inline(&written);
    assert_eq!(back.text, "ab cd ef");
    let kinds: Vec<_> = back
        .marks
        .iter()
        .map(|m| (m.kind.clone(), m.range.clone()))
        .collect();
    assert_eq!(
        kinds,
        [
            (MarkKind::Bold, 0..5),
            (MarkKind::Italic, 3..5),
            (MarkKind::Italic, 6..8)
        ]
    );
}

#[test]
fn mid_word_marks_get_zero_width_separators() {
    let rich = Rich {
        text: "abcde".into(),
        marks: vec![Mark {
            range: 1..3,
            kind: MarkKind::Bold,
        }],
        atoms: vec![],
    };
    let written = org_syntax::write_inline(&rich);
    assert_eq!(written, "a\u{200B}*bc*\u{200B}de");
    let back = org_syntax::parse_inline(&written);
    assert_eq!(back.marks.len(), 1);
    assert_eq!(&back.text[back.marks[0].range.clone()], "bc");
}

#[test]
fn edited_blocks_use_canonical_layout() {
    let mut doc = org_syntax::parse("* TODO Task :a:\nDEADLINE: <2025-05-28 Wed 23:00>\n");
    let BlockKind::Planning(p) = &mut doc.blocks[1].kind else {
        panic!()
    };
    let When::At(m) = &mut p.items[0].stamp.when else {
        panic!()
    };
    m.date = m.date.succ_opt().unwrap();
    doc.forget_sources();
    assert_eq!(
        org_syntax::write(&doc),
        "* TODO Task :a:\nDEADLINE: <2025-05-29 Thu 23:00>\n"
    );
}

#[test]
fn todo_keywords_cycle_like_org() {
    let doc = org_syntax::parse(SAMPLE);
    let k = org_syntax::TodoKeywords::of(&doc);
    assert_eq!(
        (k.open.join(" "), k.done.join(" ")),
        ("TODO NEXT WAIT".into(), "DONE CANCELLED".into())
    );
    assert_eq!(k.next(None, true).as_deref(), Some("TODO"));
    assert_eq!(k.next(Some("WAIT"), true).as_deref(), Some("DONE"));
    assert_eq!(k.next(Some("CANCELLED"), true), None);
    assert_eq!(k.next(None, false).as_deref(), Some("CANCELLED"));
    let plain = org_syntax::TodoKeywords::of(&org_syntax::parse("* x\n"));
    assert_eq!(plain.next(Some("TODO"), true).as_deref(), Some("DONE"));
}
