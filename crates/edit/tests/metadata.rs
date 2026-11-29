//! TODO states, priorities, tags, planning and timestamps.
#![allow(unused_imports)]
mod common;
use common::*;
use org_edit::{Dir, Editor, Pos, Selection, Unit};
use org_model::{BlockKind, MarkKind};

fn noon() -> chrono::NaiveDateTime {
    chrono::NaiveDate::from_ymd_opt(2025, 5, 29)
        .unwrap()
        .and_hms_opt(12, 5, 0)
        .unwrap()
}

#[test]
fn todo_cycles_and_done_records_closed() {
    let mut e = editor("* Write report\nDEADLINE: <2025-05-28 Wed 23:00>\nBody\n");
    caret(&mut e, 2, 0);
    e.cycle_todo(2, true, noon());
    assert_eq!(
        e.org(),
        "* TODO Write report\nDEADLINE: <2025-05-28 Wed 23:00>\nBody\n"
    );
    e.cycle_todo(2, true, noon());
    assert_eq!(
        e.org(),
        "* DONE Write report\nCLOSED: [2025-05-29 Thu 12:05] DEADLINE: <2025-05-28 Wed 23:00>\nBody\n"
    );
    e.cycle_todo(2, true, noon());
    assert_eq!(
        e.org(),
        "* Write report\nDEADLINE: <2025-05-28 Wed 23:00>\nBody\n"
    );
    assert_eq!(e.sel.head.block, 2, "caret stays on the body");
}

#[test]
fn closing_a_task_without_planning_adds_the_line() {
    let mut e = editor("* TODO Call\n\nBody\n");
    caret(&mut e, 1, 1);
    e.cycle_todo(0, true, noon());
    assert_eq!(
        e.org(),
        "* DONE Call\nCLOSED: [2025-05-29 Thu 12:05]\n\nBody\n"
    );
    assert_eq!(
        e.sel.head,
        org_edit::Pos::new(2, 1),
        "caret follows the body down"
    );
    e.undo();
    assert_eq!(e.org(), "* TODO Call\n\nBody\n");
}

#[test]
fn priority_and_tags() {
    let mut e = editor("#+PRIORITIES: A F E\n* Task\n");
    e.cycle_priority(1, true);
    e.cycle_priority(1, false);
    e.cycle_priority(1, false);
    assert_eq!(e.org(), "#+PRIORITIES: A F E\n* [#F] Task\n");
    e.set_tags(1, vec!["work".into(), ":home:".into(), "bad tag".into()]);
    assert_eq!(e.org(), "#+PRIORITIES: A F E\n* [#F] Task :work:home:\n");
}

#[test]
fn timestamps_insert_change_and_remove() {
    let mut e = editor("Meet\n");
    caret(&mut e, 0, 4);
    let today = org_syntax::parse_timestamp("<2025-05-28 Wed>").unwrap().0;
    let at = e.insert_timestamp(today.clone());
    assert_eq!(e.org(), "Meet<2025-05-28 Wed>\n");
    let moved = org_edit::read_date::read_date(
        "fri 14:00",
        &today,
        chrono::NaiveDate::from_ymd_opt(2025, 5, 28).unwrap(),
    )
    .unwrap();
    e.set_timestamp(at.block, at.offset, moved);
    assert_eq!(e.org(), "Meet<2025-05-30 Fri 14:00>\n");
    e.remove_atom(at.block, at.offset);
    assert_eq!(e.org(), "Meet\n");
}

#[test]
fn moving_a_deadline_changes_only_that_stamp() {
    let src = "* DONE Lab 6\nCLOSED: [2024-12-05 Thu 12:25] DEADLINE: <2024-12-04 Wed 23:00>\n";
    let mut e = editor(src);
    let deadline = org_syntax::parse_timestamp("<2024-12-04 Wed 23:00>")
        .unwrap()
        .0;
    let today = chrono::NaiveDate::from_ymd_opt(2024, 12, 1).unwrap();
    let moved = org_edit::read_date::read_date("12-05", &deadline, today).unwrap();
    e.set_planning(0, org_model::PlanningKind::Deadline, Some(moved));
    assert_eq!(
        e.org(),
        "* DONE Lab 6\nCLOSED: [2024-12-05 Thu 12:25] DEADLINE: <2024-12-05 Thu 23:00>\n"
    );
}

#[test]
fn typing_a_todo_heading() {
    let mut e = editor("");
    type_keys(&mut e, "* TODO [#A] Buy milk");
    let h = e.heading(0).unwrap();
    assert_eq!(
        (h.keyword.as_deref(), h.priority),
        (Some("TODO"), Some('A'))
    );
    assert_eq!(e.rich(0).text, "Buy milk");
    assert_eq!(e.org(), "* TODO [#A] Buy milk\n");
}

#[test]
fn todo_words_later_in_a_title_stay_text() {
    let mut e = editor("");
    type_keys(&mut e, "* Notes on TODO lists");
    assert_eq!(e.heading(0).unwrap().keyword, None);
}

#[test]
fn every_heading_level_can_be_typed() {
    for level in 1..=6 {
        let mut e = editor("");
        type_keys(&mut e, &format!("{} Title", "*".repeat(level)));
        assert_eq!(e.heading(0).map(|h| h.level), Some(level), "level {level}");
    }
}

#[test]
fn deleting_a_star_raises_a_heading() {
    let mut e = editor("** Plan\n\nBody\n");
    caret(&mut e, 0, 0);
    e.move_caret(Dir::Back, Unit::Grapheme, false);
    assert_eq!(e.source_line(), Some(0));
    assert_eq!(e.rich(0).text, "** Plan", "the Org line is editable text");
    e.move_caret(Dir::Back, Unit::Grapheme, false);
    e.delete(Dir::Back, Unit::Grapheme);
    caret(&mut e, 1, 0);
    assert_eq!(e.source_line(), None);
    assert_eq!(e.org(), "* Plan\n\nBody\n");
}

#[test]
fn typing_a_star_lowers_a_heading_and_todo_can_be_typed_in() {
    let mut e = editor("* Plan\n\nBody\n");
    caret(&mut e, 0, 0);
    e.delete(Dir::Back, Unit::Grapheme);
    type_keys(&mut e, "TODO ");
    caret(&mut e, 0, 0);
    type_keys(&mut e, "*");
    caret(&mut e, 1, 0);
    assert_eq!(e.org(), "** TODO Plan\n\nBody\n");
    assert_eq!(e.heading(0).unwrap().keyword.as_deref(), Some("TODO"));
}

#[test]
fn removing_the_todo_as_text() {
    let mut e = editor("* TODO [#A] Plan :work:\n\nBody\n");
    caret(&mut e, 0, 0);
    e.move_caret(Dir::Back, Unit::Grapheme, false);
    assert_eq!(e.rich(0).text, "* TODO [#A] Plan :work:");
    for _ in 0.."TODO [#A] ".len() {
        e.delete(Dir::Back, Unit::Grapheme);
    }
    assert_eq!(e.rich(0).text, "* Plan :work:", "{:?}", e.rich(0).text);
    caret(&mut e, 1, 0);
    let h = e.heading(0).unwrap();
    assert_eq!(
        (h.keyword.as_deref(), h.priority, h.tags.clone()),
        (None, None, vec!["work".to_owned()])
    );
}

#[test]
fn deleting_all_stars_makes_a_paragraph() {
    let mut e = editor("* Plan\n\nBody\n");
    caret(&mut e, 0, 0);
    e.delete(Dir::Back, Unit::Grapheme);
    e.delete(Dir::Back, Unit::Grapheme);
    e.delete(Dir::Back, Unit::Grapheme);
    caret(&mut e, 1, 0);
    assert_eq!(e.org(), "Plan\n\nBody\n");
}

#[test]
fn keywords_in_any_case_and_undo_gives_the_word_back() {
    let mut e = editor("");
    type_keys(&mut e, "* todo [#b] call");
    let h = e.heading(0).unwrap();
    assert_eq!(
        (h.keyword.as_deref(), h.priority),
        (Some("TODO"), Some('B'))
    );
    assert_eq!(e.org(), "* TODO [#B] call\n");
    let mut e = editor("");
    type_keys(&mut e, "* Done ");
    assert_eq!(e.heading(0).unwrap().keyword.as_deref(), Some("DONE"));
    e.undo();
    assert_eq!(
        (
            e.heading(0).unwrap().keyword.clone(),
            e.rich(0).text.as_str()
        ),
        (None, "Done ")
    );
}

#[test]
fn the_title_is_editable_and_can_be_typed() {
    let mut e = editor("#+title: MCA\n\nBody\n");
    caret(&mut e, 0, 3);
    type_keys(&mut e, " notes");
    assert_eq!(e.org(), "#+title: MCA notes\n\nBody\n");
    let mut e = editor("");
    type_keys(&mut e, "#+title: Hey");
    e.enter();
    type_keys(&mut e, "Text");
    assert_eq!(e.org(), "#+title: Hey\n\nText\n");
    assert!(matches!(
        e.doc.blocks[0].kind,
        org_model::BlockKind::Title(_)
    ));
}

#[test]
fn a_typed_planning_line_becomes_the_headings_planning() {
    let mut e = editor("");
    type_keys(&mut e, "* Report");
    e.enter();
    type_keys(
        &mut e,
        "DEADLINE: <2025-05-29 Thu 23:00 +1w> SCHEDULED: <2025-05-27 Tue>",
    );
    e.enter();
    type_keys(&mut e, "Text");
    assert_eq!(
        e.org(),
        "* Report\nDEADLINE: <2025-05-29 Thu 23:00 +1w> SCHEDULED: <2025-05-27 Tue>\nText\n"
    );
    assert!(matches!(
        e.doc.blocks[1].kind,
        org_model::BlockKind::Planning(_)
    ));
    // Not under a heading: a paragraph like any other.
    let mut e = editor("Intro\n");
    caret(&mut e, 0, 5);
    e.enter();
    type_keys(&mut e, "DEADLINE: <2025-05-29 Thu>");
    e.enter();
    assert!(matches!(
        e.doc.blocks[1].kind,
        org_model::BlockKind::Paragraph(_)
    ));
}

/// Heading metadata typed every way a person might: each case is a start,
/// what they do, and the heading it must give (keyword, priority, title,
/// tags) and its Org.
#[test]
fn heading_metadata_typed_every_way() {
    type Case = (
        &'static str,
        &'static dyn Fn(&mut org_edit::Editor),
        &'static str,
    );
    let cases: &[Case] = &[
        (
            "",
            &|e| type_keys(e, "* TODO [#A] yeah"),
            "* TODO [#A] yeah\n",
        ),
        (
            "",
            &|e| type_keys(e, "* todo [a] yeah"),
            "* TODO [#A] yeah\n",
        ),
        (
            "* TODO yeah\n",
            &|e| {
                caret(e, 0, 0);
                type_keys(e, "[#b] ");
            },
            "* TODO [#B] yeah\n",
        ),
        (
            "* yeah\n",
            &|e| {
                caret(e, 0, 0);
                type_keys(e, "Todo ");
            },
            "* TODO yeah\n",
        ),
        (
            "* TODO yeah\nBody\n",
            &|e| {
                caret(e, 0, 4);
                type_keys(e, " :what:hello:");
                caret(e, 1, 0);
            },
            "* TODO yeah :what:hello:\nBody\n",
        ),
        (
            "* TODO yeah\n",
            &|e| {
                caret(e, 0, 4);
                type_keys(e, " :what:");
                e.enter();
                type_keys(e, "Body");
            },
            "* TODO yeah :what:\nBody\n",
        ),
        (
            "* yeah :a:\nBody\n",
            &|e| {
                e.open_tags(0, None);
                type_keys(e, "b:");
                caret(e, 1, 0);
            },
            "* yeah :a:b:\nBody\n",
        ),
        (
            "* yeah :a:\nBody\n",
            &|e| {
                // → steps into the tags; select them with the space; delete.
                caret(e, 0, 4);
                e.move_caret(org_edit::Dir::Forward, org_edit::Unit::Grapheme, false);
                assert_eq!(e.sel.head, Pos::new(0, 6), "inside the first tag");
                select(e, (0, 4), (0, 8));
                e.delete(org_edit::Dir::Back, org_edit::Unit::Grapheme);
                caret(e, 1, 0);
            },
            "* yeah\nBody\n",
        ),
        (
            "* yeah :work:\nBody\n",
            &|e| {
                // Typed after the existing tags: they join them.
                caret(e, 0, 4);
                type_keys(e, " :home:");
                caret(e, 1, 0);
            },
            "* yeah :work:home:\nBody\n",
        ),
        (
            "* yeah :a:b:\nBody\n",
            &|e| {
                // A click on tag b: only the tags open, caret after b.
                e.open_tags(0, Some(1));
                assert_eq!(e.rich(0).text, "yeah :a:b:");
                assert_eq!(e.sel.head, Pos::new(0, 9));
                type_keys(e, "c");
                caret(e, 1, 0);
            },
            "* yeah :a:bc:\nBody\n",
        ),
    ];
    for (n, (start, act, want)) in cases.iter().enumerate() {
        let mut e = editor(start);
        act(&mut e);
        assert_eq!(e.org(), *want, "case {n}: from {start:?}");
        let back = org_syntax::parse(want);
        let (BlockKind::Heading(got), BlockKind::Heading(exp)) =
            (&e.doc.blocks[0].kind, &back.blocks[0].kind)
        else {
            panic!("case {n}: not a heading");
        };
        assert_eq!(
            (&got.keyword, got.priority, &got.title.text, &got.tags),
            (&exp.keyword, exp.priority, &exp.title.text, &exp.tags),
            "case {n}: the page shows what the Org says"
        );
    }
    // Without its closing colon, `:what` is text, as in Org.
    let mut e = editor("* yeah\nBody\n");
    caret(&mut e, 0, 4);
    type_keys(&mut e, " :what");
    caret(&mut e, 1, 0);
    assert!(e.heading(0).unwrap().tags.is_empty());
}

/// Settings lines typed into an empty note: nothing else to write in yet,
/// Enter still gives a line below.
#[test]
fn settings_lines_typed_into_an_empty_note() {
    for (line, want) in [
        ("#+test: x", "#+test: x\nbody\n"),
        ("#+author: me", "#+author: me\nbody\n"),
        ("#+title: Hello", "#+title: Hello\n\nbody\n"),
    ] {
        let mut e = editor("");
        type_keys(&mut e, line);
        e.enter();
        type_keys(&mut e, "body");
        assert_eq!(e.org(), want, "{line}");
    }
}

#[test]
fn a_heading_opened_as_source_and_left_unchanged_keeps_its_spacing() {
    let org = "*   TODO  Plan  :a:\n\nBody\n";
    let mut e = editor(org);
    caret(&mut e, 0, 0);
    e.move_caret(Dir::Back, Unit::Grapheme, false);
    assert_eq!(e.source_line(), Some(0));
    assert_eq!(e.rich(0).text, "*   TODO  Plan  :a:", "the line as written");
    caret(&mut e, 1, 0);
    e.move_caret(Dir::Forward, Unit::Grapheme, false);
    assert_eq!(e.source_line(), None);
    assert_eq!(e.org(), org);
}
