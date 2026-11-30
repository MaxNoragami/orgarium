//! What the parser reads in the sample note.
use org_model::*;

const SAMPLE: &str = include_str!("../../testkit/fixed/sample.org");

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
fn sample_round_trips_exactly() {
    let doc = org_syntax::parse(SAMPLE);
    assert_eq!(org_syntax::write(&doc), SAMPLE);
}

#[test]
fn sample_structure() {
    let doc = org_syntax::parse(SAMPLE);
    let h = headings(&doc);
    assert_eq!(h[0].keyword.as_deref(), Some("NEXT"));
    assert_eq!(h[0].priority, Some(org_model::Priority(b'A')));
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
fn planning_items_know_where_they_are_in_their_line() {
    let line = "  SCHEDULED: <2025-05-28  Wed>\tDEADLINE:  <2025-05-28 Wed 23:00> ";
    let doc = org_syntax::parse(&format!("* Task\n{line}\n"));
    let BlockKind::Planning(p) = &doc.blocks[1].kind else {
        panic!("a planning line")
    };
    let parts: Vec<_> = p
        .items
        .iter()
        .map(|it| (&line[it.range.clone()], &line[it.date.clone()]))
        .collect();
    assert_eq!(
        parts,
        [
            ("SCHEDULED: <2025-05-28  Wed>", "<2025-05-28  Wed>"),
            (
                "DEADLINE:  <2025-05-28 Wed 23:00>",
                "<2025-05-28 Wed 23:00>"
            )
        ]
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
