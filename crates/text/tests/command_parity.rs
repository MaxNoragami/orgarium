//! Each heading and list command writes the text Org's own command writes, compared with Org in Emacs.
use org_model::Moment;
use org_text::{Selection, TextEditor};
use std::path::Path;

/// Org's `org-tags-column` of -77: a headline with tags that end at column 77.
fn aligned(head: &str, tags: &str) -> String {
    let pad = 77usize.saturating_sub(head.len() + tags.len()).max(1);
    format!("{head}{}{tags}", " ".repeat(pad))
}

/// Each case: a command, the text, and the text the caret starts at.
fn cases() -> Vec<(&'static str, String, &'static str)> {
    let done = "* DONE x\nCLOSED: [2026-11-01 Sun 10:00]\nbody\n";
    let mut c: Vec<(&str, String, &str)> = vec![
        ("todo-right", "* x\n".into(), "x"),
        ("todo-right", "* TODO x\nbody\n".into(), "x"),
        ("todo-right", "* TODO x\nbody\n".into(), "body"),
        ("todo-right", done.into(), "x"),
        (
            "todo-right",
            "* TODO x\nSCHEDULED: <2026-11-20 Fri>\n".into(),
            "x",
        ),
        ("todo-left", "* TODO [#A] x\n".into(), "x"),
        (
            "todo-left",
            "* DONE x\nCLOSED: [2026-11-01 Sun 10:00] DEADLINE: <2026-12-01 Tue>\n".into(),
            "x",
        ),
        (
            "todo-right",
            "#+TODO: NEXT WAIT | DONE\n* WAIT x\n".into(),
            "x",
        ),
        (
            "todo-left",
            "#+TODO: NEXT WAIT | DONE\n* NEXT x\n".into(),
            "x",
        ),
        ("priority-up", "* x\n".into(), "x"),
        ("priority-down", "* x\n".into(), "x"),
        ("priority-up", "* [#A] x\n".into(), "x"),
        ("priority-up", "* [#C] x\n".into(), "x"),
        ("priority-down", "* [#C] x\n".into(), "x"),
        (
            "priority-down",
            "#+PRIORITIES: A E C\n* [#D] x\n".into(),
            "x",
        ),
        ("priority-up", "#+PRIORITIES: A E C\n* x\n".into(), "x"),
        ("checkbox", "- [ ] a\n- [-] b\n- [X] c\n".into(), "a"),
        ("checkbox", "- [ ] a\n- [-] b\n- [X] c\n".into(), "b"),
        ("checkbox", "- [ ] a\n- [-] b\n- [X] c\n".into(), "c"),
        ("checkbox", "1. [ ] one\n".into(), "one"),
        ("checkbox", "- plain\n".into(), "plain"),
        ("demote", "* a\n** b\n".into(), "a"),
        ("promote", "* a\n** b\n".into(), "b"),
        ("promote", "* a\n".into(), "a"),
        (
            "demote",
            "* a\nSCHEDULED: <2026-11-20 Fri>\nbody\n".into(),
            "a",
        ),
        ("demote-subtree", "* a\n** b\n*** c\n* d\n".into(), "a"),
        ("promote-subtree", "** a\n*** b\nbody\n** c\n".into(), "a"),
        ("promote-subtree", "* a\n** b\n".into(), "a"),
    ];
    let tagged = format!("{}\n** b\n", aligned("* TODO a", ":t:"));
    c.push(("demote", tagged.clone(), "a"));
    c.push(("demote-subtree", tagged, "a"));
    c.push(("todo-left", format!("{}\n", aligned("* x", ":a:")), "x"));
    c.push((
        "todo-right",
        format!("{}\n", aligned("* TODO x", ":a:b:")),
        "x",
    ));
    c.push((
        "priority-up",
        format!("{}\n", aligned("* TODO [#B] x", ":a:")),
        "x",
    ));
    c.push(("priority-down", format!("{}\n", aligned("* x", ":a:")), "x"));
    let deep = format!("* a\n{}\n", aligned("** b", ":t:x:"));
    c.push(("promote", deep, "b"));
    c
}

/// Where the app writes other text than Org, on purpose: a command, the text, the text the caret starts at, what the app writes, and why.
const EXCEPTIONS: [(&str, &str, &str, &str, &str); 3] = [
    (
        "todo-left",
        "* x :a:\n",
        "x",
        "* DONE x :a:\nCLOSED: [2026-11-27 Fri 10:05]\n",
        "Org aligns tags to its tags column; the app keeps them in the column they were in",
    ),
    (
        "priority-up",
        "* TODO [#B] x :a:\n",
        "x",
        "* TODO [#A] x :a:\n",
        "Org aligns tags to its tags column; the app keeps them in the column they were in",
    ),
    (
        "checkbox",
        "- [ ] long\n  more\n",
        "more",
        "- [X] long\n  more\n",
        "Org toggles only from an item's first line; the app from any line of the item",
    ),
];

fn now() -> Moment {
    Moment {
        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 27).unwrap(),
        time: chrono::NaiveTime::from_hms_opt(10, 5, 0),
        until: None,
    }
}

/// Run `command` as the page's key for it does.
fn run(command: &str, text: &str, at: usize) -> String {
    let mut e = TextEditor::new(text);
    e.set_selection(Selection::caret(at));
    let h = e.heading_at_caret();
    match (command, h) {
        ("checkbox", _) => _ = e.toggle_checkbox_at_caret(),
        ("todo-right", Some(h)) => e.cycle_todo(h, true, now()),
        ("todo-left", Some(h)) => e.cycle_todo(h, false, now()),
        ("priority-up", Some(h)) => e.shift_priority(h, true),
        ("priority-down", Some(h)) => e.shift_priority(h, false),
        ("demote", Some(h)) => _ = e.shift_level(h, true, false),
        ("promote", Some(h)) => _ = e.shift_level(h, false, false),
        ("demote-subtree", Some(h)) => _ = e.shift_level(h, true, true),
        ("promote-subtree", Some(h)) => _ = e.shift_level(h, false, true),
        _ => panic!("{command} has no heading in {text:?}"),
    }
    e.text().to_owned()
}

#[test]
fn heading_and_checkbox_commands_write_what_org_writes() {
    let emacs = match testkit::emacs::Emacs::find() {
        Ok(e) => e,
        Err(why) => return testkit::skipped("Org commands", &why),
    };
    let mut cases = cases();
    let named = cases.len();
    cases.extend(EXCEPTIONS.map(|(c, t, n, _, _)| (c, t.to_owned(), n)));
    let docs: Vec<String> = cases
        .iter()
        .map(|(cmd, text, needle)| format!("{cmd}\n{}\n{text}", text.find(needle).unwrap()))
        .collect();
    let docs: Vec<&str> = docs.iter().map(String::as_str).collect();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/commands.el");
    let (_, theirs) = emacs.run(&script, &docs);
    let mut wrong = Vec::new();
    let (theirs, odd) = theirs.split_at(named);
    for ((cmd, text, needle), org) in cases.iter().zip(theirs) {
        let ours = run(cmd, text, text.find(needle).unwrap());
        if ours != *org {
            wrong.push(format!(
                "{cmd} at {needle:?} in {text:?}:\n ours {ours:?}\n  org {org:?}"
            ));
        }
    }
    for ((cmd, text, needle, app, why), org) in EXCEPTIONS.iter().zip(odd) {
        assert_ne!(app, org, "{why}: Org now writes what the app does");
        assert_eq!(run(cmd, text, text.find(needle).unwrap()), *app, "{why}");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
