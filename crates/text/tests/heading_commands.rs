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

/// A heading line, a command on it, the line it gives, and the state, priority, title and tags read from that.
type Case = (
    &'static str,
    fn(&mut TextEditor),
    &'static str,
    (
        Option<&'static str>,
        Option<char>,
        &'static str,
        &'static [&'static str],
    ),
);

/// As `org-todo`, `org-priority` and `org-set-tags` write them: a priority after the state whatever the spaces; a state or priority removed keeping the rest, the tags in their column; a state or priority before bare tags keeping them tags; tags after the title, over its trailing spaces.
const CASES: [Case; 14] = [
    (
        "*  TODO x\n",
        |e| e.set_priority(0, A),
        "*  TODO [#A] x\n",
        (Some("TODO"), Some('A'), "x", &[]),
    ),
    (
        "*  TODO  [#B]  x  :a:\n",
        |e| e.set_priority(0, A),
        "*  TODO  [#A]  x  :a:\n",
        (Some("TODO"), Some('A'), "x", &["a"]),
    ),
    (
        "* TODO \n",
        |e| e.set_priority(0, A),
        "* TODO [#A]\n",
        (Some("TODO"), Some('A'), "", &[]),
    ),
    (
        "* TODO :a:\n",
        |e| e.set_todo(0, None, now()),
        "*      :a:\n",
        (None, None, "", &["a"]),
    ),
    (
        "* [#A] :a:\n",
        |e| e.set_priority(0, None),
        "*      :a:\n",
        (None, None, "", &["a"]),
    ),
    (
        "*  TODO  [#B]  x\n",
        |e| e.set_todo(0, None, now()),
        "*  [#B]  x\n",
        (None, Some('B'), "x", &[]),
    ),
    (
        "* :a:\n",
        |e| e.set_todo(0, Some("TODO"), now()),
        "* TODO :a:\n",
        (Some("TODO"), None, "", &["a"]),
    ),
    (
        "* :a:\n",
        |e| e.set_priority(0, A),
        "* [#A] :a:\n",
        (None, Some('A'), "", &["a"]),
    ),
    (
        "* [#A]\n",
        |e| e.set_tags(0, &["b".into()]),
        "* [#A] :b:\n",
        (None, Some('A'), "", &["b"]),
    ),
    (
        "* x\n",
        |e| e.set_todo(0, Some("TODO"), now()),
        "* TODO x\n",
        (Some("TODO"), None, "x", &[]),
    ),
    (
        "* x   \n",
        |e| e.set_tags(0, &["b".into()]),
        "* x :b:\n",
        (None, None, "x", &["b"]),
    ),
    (
        "* x\r\n",
        |e| e.set_tags(0, &["b".into()]),
        "* x :b:\r\n",
        (None, None, "x", &["b"]),
    ),
    (
        "* :a:\n",
        |e| e.set_tags(0, &[]),
        "* \n",
        (None, None, "", &[]),
    ),
    (
        "*  TODO  [#B]  x  :a:\n",
        |e| e.set_tags(0, &[]),
        "*  TODO  [#B]  x\n",
        (Some("TODO"), Some('B'), "x", &[]),
    ),
];

#[test]
fn state_priority_and_tags_write_what_orgs_commands_write() {
    for (before, command, line, (state, priority, title, tags)) in CASES {
        let (text, h) = after(before, command);
        assert_eq!(text, line, "{before:?}");
        let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
        assert_eq!(
            meta(&h),
            (state, priority, title.into(), tags),
            "{before:?}"
        );
    }
}

#[test]
fn a_priority_cookie_org_cannot_read_is_text() {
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
