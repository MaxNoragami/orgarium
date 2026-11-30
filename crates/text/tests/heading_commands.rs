//! Setting a heading's state, priority and tags gives the line Org's own commands write, and the metadata Org reads in it.
use org_model::{BlockKind, Heading, Moment};
use org_text::TextEditor;

fn now() -> Moment {
    Moment {
        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 29).unwrap(),
        time: None,
        until: None,
    }
}

/// The text after `f` runs on the heading of `text`, and the heading read from it.
fn after(text: &str, f: impl FnOnce(&mut TextEditor)) -> (String, Heading) {
    let mut e = TextEditor::new(text);
    f(&mut e);
    let BlockKind::Heading(h) = &e.note.doc().blocks[0].kind else {
        panic!("no heading in {:?}", e.text())
    };
    (e.text().to_owned(), h.clone())
}

/// A heading's state, priority, title text and tags.
fn meta(h: &Heading) -> (Option<&str>, Option<char>, String, Vec<String>) {
    let title = h.title.text.clone();
    let p = h.priority.map(|p| p.to_string().chars().next().unwrap());
    (h.keyword.as_deref(), p, title, h.tags.clone())
}

const A: Option<org_model::Priority> = Some(org_model::Priority(b'A'));

#[test]
fn a_priority_goes_after_the_state_whatever_the_spaces() {
    let (text, h) = after("*  TODO x\n", |e| e.set_priority(0, A));
    assert_eq!(text, "*  TODO [#A] x\n", "as org-priority writes it");
    assert_eq!(meta(&h), (Some("TODO"), Some('A'), "x".into(), vec![]));
    let (text, h) = after("*  TODO  [#B]  x  :a:\n", |e| e.set_priority(0, A));
    assert_eq!(text, "*  TODO  [#A]  x  :a:\n");
    assert_eq!(
        meta(&h),
        (Some("TODO"), Some('A'), "x".into(), vec!["a".into()])
    );
    let (text, h) = after("* TODO \n", |e| e.set_priority(0, A));
    assert_eq!(text, "* TODO [#A]\n");
    assert_eq!(meta(&h), (Some("TODO"), Some('A'), "".into(), vec![]));
}

#[test]
fn removing_a_state_or_priority_keeps_the_rest() {
    let (text, h) = after("* TODO :a:\n", |e| e.set_todo(0, None, now()));
    assert_eq!(
        text, "*      :a:\n",
        "the tags keep their column, as org-todo keeps them in its own"
    );
    assert_eq!(meta(&h), (None, None, "".into(), vec!["a".into()]));
    let (text, h) = after("* [#A] :a:\n", |e| e.set_priority(0, None));
    assert_eq!(text, "*      :a:\n", "the tags keep their column");
    assert_eq!(meta(&h), (None, None, "".into(), vec!["a".into()]));
    let (text, h) = after("*  TODO  [#B]  x\n", |e| e.set_todo(0, None, now()));
    assert_eq!(text, "*  [#B]  x\n");
    assert_eq!(meta(&h), (None, Some('B'), "x".into(), vec![]));
}

#[test]
fn a_state_or_priority_before_bare_tags_keeps_them_tags() {
    let (text, h) = after("* :a:\n", |e| e.set_todo(0, Some("TODO"), now()));
    assert_eq!(text, "* TODO :a:\n", "as org-todo writes it");
    assert_eq!(meta(&h), (Some("TODO"), None, "".into(), vec!["a".into()]));
    let (text, h) = after("* :a:\n", |e| e.set_priority(0, A));
    assert_eq!(text, "* [#A] :a:\n", "as org-priority writes it");
    assert_eq!(meta(&h), (None, Some('A'), "".into(), vec!["a".into()]));
    let (text, h) = after("* [#A]\n", |e| e.set_tags(0, &["b".into()]));
    assert_eq!(text, "* [#A] :b:\n", "as org-set-tags writes it");
    assert_eq!(meta(&h), (None, Some('A'), "".into(), vec!["b".into()]));
}

#[test]
fn a_state_alone_is_a_state_and_a_priority_cookie_org_cannot_read_is_text() {
    let (text, h) = after("* x\n", |e| e.set_todo(0, Some("TODO"), now()));
    assert_eq!(text, "* TODO x\n");
    assert_eq!(meta(&h).0, Some("TODO"));
    let (_, h) = after("* TODO\n", |_| {});
    assert_eq!(meta(&h), (Some("TODO"), None, "".into(), vec![]));
    for text in ["* [#字] x\n", "* [#07] x\n", "* [#65] x\n", "* [#AB] x\n"] {
        let (_, h) = after(text, |_| {});
        assert_eq!(meta(&h).1, None, "{text:?}");
    }
    let (_, h) = after("* [#64] x\n", |_| {});
    assert_eq!(
        h.priority,
        Some(org_model::Priority(64)),
        "a number up to 64"
    );
}

#[test]
fn tags_go_after_the_title_and_replace_trailing_spaces() {
    let (text, h) = after("* x   \n", |e| e.set_tags(0, &["b".into()]));
    assert_eq!(text, "* x :b:\n", "as org-set-tags writes it");
    assert_eq!(meta(&h), (None, None, "x".into(), vec!["b".into()]));
    let (text, h) = after("* x\r\n", |e| e.set_tags(0, &["b".into()]));
    assert_eq!(text, "* x :b:\r\n");
    assert_eq!(meta(&h).3, ["b"]);
    let (text, _) = after("* :a:\n", |e| e.set_tags(0, &[]));
    assert_eq!(text, "* \n", "as org-set-tags writes it");
    let (text, h) = after("*  TODO  [#B]  x  :a:\n", |e| e.set_tags(0, &[]));
    assert_eq!(text, "*  TODO  [#B]  x\n", "as org-set-tags writes it");
    assert_eq!(meta(&h), (Some("TODO"), Some('B'), "x".into(), vec![]));
}

fn stamp(s: &str) -> org_model::Timestamp {
    org_syntax::parse_timestamp(s).unwrap().0
}

#[test]
fn a_planning_command_changes_only_its_own_item() {
    use org_model::PlanningKind::{Closed, Deadline, Scheduled};
    let line = "  SCHEDULED: <2025-05-28  Wed>\tDEADLINE:  <2025-05-28 Wed 23:00> ";
    let note = format!("* Task\n{line}\nBody\n");
    let cases: [(_, _, &str); 4] = [
        (
            Deadline,
            Some("<2025-05-29 Thu 23:00>"),
            "  SCHEDULED: <2025-05-28  Wed>\tDEADLINE:  <2025-05-29 Thu 23:00> ",
        ),
        (Scheduled, None, "  DEADLINE:  <2025-05-28 Wed 23:00> "),
        (Deadline, None, "  SCHEDULED: <2025-05-28  Wed> "),
        (
            Closed,
            Some("[2025-05-28 Wed 10:00]"),
            "  CLOSED: [2025-05-28 Wed 10:00] SCHEDULED: <2025-05-28  Wed>\tDEADLINE:  <2025-05-28 Wed 23:00> ",
        ),
    ];
    for (kind, date, after) in cases {
        let mut e = TextEditor::new(note.as_str());
        e.set_planning(0, kind, date.map(stamp));
        assert_eq!(
            e.text(),
            format!("* Task\n{after}\nBody\n"),
            "{kind:?} {date:?}"
        );
    }
    let mut e = TextEditor::new("* Task\nSCHEDULED: <2025-05-28  Wed>\nBody\n");
    e.set_planning(0, Deadline, Some(stamp("<2025-05-30 Fri>")));
    assert_eq!(
        e.text(),
        "* Task\nSCHEDULED: <2025-05-28  Wed> DEADLINE: <2025-05-30 Fri>\nBody\n"
    );
    e.set_planning(0, Scheduled, None);
    e.set_planning(0, Deadline, None);
    assert_eq!(e.text(), "* Task\nBody\n");
    e.set_planning(0, Scheduled, Some(stamp("<2025-05-28 Wed>")));
    assert_eq!(e.text(), "* Task\nSCHEDULED: <2025-05-28 Wed>\nBody\n");
}
