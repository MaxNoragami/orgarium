//! Each heading and list command, alone or pressed again and again, writes the text Org's own command writes and fails where Org's fails, compared with Org in Emacs.
use org_model::Moment;
use org_text::{Selection, TextEditor};
use std::path::Path;

/// Org's `org-tags-column` of -77: a headline with tags that end at column 77, as `string-width` counts.
fn aligned(head: &str, tags: &str) -> String {
    let pad = 77usize
        .saturating_sub(org_syntax::width(head) + tags.len())
        .max(1);
    format!("{head}{}{tags}", " ".repeat(pad))
}

/// A case: the commands one after another, the text, the text the caret starts at, and each command's status, `ok` or `error`.
type Case = (&'static str, String, &'static str, &'static str);

fn case(commands: &'static str, text: &str, at: &'static str, status: &'static str) -> Case {
    (commands, text.to_owned(), at, status)
}

fn heading_cases() -> Vec<Case> {
    let done = "* DONE x\nCLOSED: [2026-11-01 Sun 10:00]\nbody\n";
    let late = "* TODO x\nDEADLINE: <2026-12-01 Tue> CLOSED: [2026-11-01 Sun 10:00]\n";
    let seqs = "#+TODO: TODO | DONE\n#+TODO: IDEA | SHIPPED\n* x\n";
    let r5 = "todo-right todo-right todo-right todo-right todo-right";
    let l5 = "todo-left todo-left todo-left todo-left todo-left";
    vec![
        case("todo-right", "* x\n", "x", "ok"),
        case("todo-right", "* TODO x\nbody\n", "body", "ok"),
        case("todo-right", done, "x", "ok"),
        case(
            "todo-right",
            "* TODO x\nSCHEDULED: <2026-11-20 Fri>\n",
            "x",
            "ok",
        ),
        case("todo-right", late, "x", "ok"),
        case(
            "todo-right",
            "#+TODO: A | B C\n* B x\nCLOSED: [2026-11-01 Sun 10:00]\n",
            "x",
            "ok",
        ),
        case("todo-left", "* TODO [#A] x\n", "x", "ok"),
        case(
            "todo-left",
            "* DONE x\nCLOSED: [2026-11-01 Sun 10:00] DEADLINE: <2026-12-01 Tue>\n",
            "x",
            "ok",
        ),
        case(
            "todo-right",
            "#+TODO: NEXT WAIT | DONE\n* WAIT x\n",
            "x",
            "ok",
        ),
        case(r5, seqs, "x", "ok ok ok ok ok"),
        case(l5, seqs, "x", "ok ok ok ok ok"),
        case(
            "todo-right todo-right todo-left",
            "* x\nbody\n* y\n",
            "body",
            "ok ok ok",
        ),
        case(
            "todo-right todo-right todo-right todo-right todo-right todo-right todo-right",
            "#+SEQ_TODO: S1 | S2\n#+TODO: T1 | T2\n#+TYP_TODO: Y1 | Y2\n#+TODO: U | V\n* x\n",
            "x",
            "ok ok ok ok ok ok ok",
        ),
        case(
            "todo-left todo-left todo-left",
            "#+SEQ_TODO: S1 | S2\n#+TYP_TODO: Y1 | Y2\n* x\n",
            "x",
            "ok ok ok",
        ),
        case(
            "todo-right",
            "* x\nCLOSED: [2026-11-01 Sun 10:00]\n",
            "x",
            "ok",
        ),
        case(
            "todo-left",
            "* x\nCLOSED: [2026-11-01 Sun 10:00]\n",
            "x",
            "ok",
        ),
        case(
            "todo-left",
            "* TODO x\nCLOSED: [2026-11-01 Sun 10:00]\n",
            "x",
            "ok",
        ),
        case(
            "todo-right",
            "#+TODO: A B | C\n* A x\nCLOSED: [2026-11-01 Sun 10:00]\n",
            "x",
            "ok",
        ),
    ]
}

fn priority_cases() -> Vec<Case> {
    let ups = "priority-up priority-up priority-up priority-up";
    let downs = "priority-down priority-down priority-down priority-down";
    vec![
        case(ups, "* x\n", "x", "ok ok ok ok"),
        case(downs, "* x\n", "x", "ok ok ok ok"),
        case("priority-up priority-down", "* x\n", "x", "ok ok"),
        case("priority-up", "* [#C] x\n", "x", "ok"),
        case(
            "priority-down",
            "#+PRIORITIES: A E C\n* [#D] x\n",
            "x",
            "ok",
        ),
        case("priority-up", "#+PRIORITIES: A E C\n* x\n", "x", "ok"),
        case("priority-up", "#+PRIORITIES: A C D\n* x\n", "x", "error"),
        case("priority-up", "#+PRIORITIES: A C\n* x\n", "x", "ok"),
        case(
            "priority-up priority-up",
            "#+PRIORITIES: 1 20 12\n* [#12] x\n",
            "x",
            "ok ok",
        ),
        case("priority-down", "#+PRIORITIES: 1 20 12\n* x\n", "x", "ok"),
        case(
            "priority-up priority-up",
            "#+PRIORITIES: 1 20 12\n* [#2] x\n",
            "x",
            "ok ok",
        ),
        case(
            "priority-down",
            "#+PRIORITIES: 1 20 12\n* [#20] x\n",
            "x",
            "ok",
        ),
        case("priority-up", "* [#5] x\n", "x", "ok"),
        case("priority-up", "* TODO [#b] x\n", "x", "ok"),
    ]
}

fn level_cases() -> Vec<Case> {
    vec![
        case("demote", "* a\n** b\n", "a", "ok"),
        case("promote", "* a\n** b\n", "b", "ok"),
        case("promote", "* a\n", "a", "error"),
        case(
            "demote",
            "* a\nSCHEDULED: <2026-11-20 Fri>\nbody\n",
            "a",
            "ok",
        ),
        case("demote-subtree", "* a\n** b\n*** c\n* d\n", "a", "ok"),
        case("promote-subtree", "** a\n*** b\nbody\n** c\n", "a", "ok"),
        case("promote-subtree", "* a\n** b\n", "a", "error"),
    ]
}

fn checkbox_cases() -> Vec<Case> {
    let tree = "* h [/] [%]\n- [-] p [0/2]\n  - [X] a\n  - [ ] b\n- [ ] q\n";
    vec![
        case("checkbox", "- [ ] a\n- [-] b\n- [X] c\n", "a", "ok"),
        case("checkbox", "- [ ] a\n- [-] b\n- [X] c\n", "b", "ok"),
        case("checkbox", "- [ ] a\n- [-] b\n- [X] c\n", "c", "ok"),
        case("checkbox", "1. [ ] one\n", "one", "ok"),
        case("checkbox", "- plain\n", "plain", "ok"),
        case("checkbox", tree, "] b", "ok"),
        case("checkbox checkbox", tree, "] b", "ok ok"),
        case("checkbox", tree, "] a", "ok"),
        case("checkbox", tree, "] p", "ok"),
        case("checkbox", tree, "] q", "ok"),
        case(
            "checkbox",
            "* h [/]\n- [ ] p\n  - [ ] a\n  - [ ] b\n",
            "] p",
            "ok",
        ),
        case(
            "checkbox",
            "* h [/]\n- plain [/]\n  - [ ] a\n  - [ ] b\n* next [/]\n- [ ] z\n",
            "] a",
            "ok",
        ),
        case(
            "checkbox",
            "* h [%]\nText [/] here.\n- [ ] a\n- [X] b\n\nMore\n- [ ] c\n",
            "] a",
            "ok",
        ),
        case("checkbox", "- [ ] a\n  - [X] b\n  - [ ] c\n", "] c", "ok"),
    ]
}

fn list_cases() -> Vec<Case> {
    vec![
        case(
            "checkbox",
            "* h [/]\n- [ ] parent\n\n\n  - [ ] child\n",
            "] child",
            "ok",
        ),
        case(
            "checkbox",
            "* h [/]\n- [ ] parent\n\n  - [ ] child\n",
            "] child",
            "ok",
        ),
        case(
            "checkbox",
            "* h [/]\n- [ ] a\n text\n- [ ] b\n",
            "] b",
            "ok",
        ),
        case(
            "checkbox",
            "* h [/]\n  - [ ] a\n text\n  - [ ] b\n",
            "] b",
            "ok",
        ),
        case(
            "checkbox",
            "* h [/]\n- [X] p [2/2]\n  - [X] a\n  - [X] b\n",
            "] p",
            "ok",
        ),
        case(
            "checkbox",
            "* h [/]\n- [ ] a\n#+begin_quote\n- [ ] q\n#+end_quote\n- [ ] b\n",
            "] b",
            "ok",
        ),
        case(
            "checkbox",
            "* h [/]\n:PROPERTIES:\n:ORDERED: t\n:END:\n- [ ] a\n- [ ] b\n",
            "] b",
            "error",
        ),
        case(
            "checkbox checkbox",
            "* h [/]\n:PROPERTIES:\n:ORDERED: t\n:END:\n- [ ] a\n- [ ] b\n",
            "] a",
            "ok ok",
        ),
        case(
            "checkbox",
            "* h [/]\n:PROPERTIES:\n:ORDERED: t\n:END:\n- [X] a\n- [X] b\n- [ ] c\n",
            "] a",
            "ok",
        ),
        case(
            "checkbox",
            "* h [/]\n:PROPERTIES:\n:ORDERED: t\n:END:\n- [ ] a\n  - [X] a1\n- [ ] b\n",
            "] b",
            "ok",
        ),
        case(
            "checkbox",
            "* h\n:PROPERTIES:\n:ORDERED: nil\n:END:\n- [ ] a\n- [ ] b\n",
            "] b",
            "ok",
        ),
    ]
}

fn tag_cases() -> Vec<Case> {
    let tagged = format!("{}\n** b\n", aligned("* TODO a", ":t:"));
    let tabbed = format!("* TODO x{}:abc:\n", "\t".repeat(8));
    vec![
        case("demote", &tagged, "a", "ok"),
        case("demote-subtree", &tagged, "a", "ok"),
        case(
            "todo-left",
            &format!("{}\n", aligned("* x", ":a:")),
            "x",
            "ok",
        ),
        case(
            "todo-right",
            &format!("{}\n", aligned("* TODO x", ":a:b:")),
            "x",
            "ok",
        ),
        case(
            "priority-up",
            &format!("{}\n", aligned("* TODO [#B] x", ":a:")),
            "x",
            "ok",
        ),
        case(
            "priority-down",
            &format!("{}\n", aligned("* x", ":a:")),
            "x",
            "ok",
        ),
        case(
            "promote",
            &format!("* a\n{}\n", aligned("** b", ":t:x:")),
            "b",
            "ok",
        ),
        case("todo-right", &tabbed, "x", "ok"),
        case("demote", &tabbed, "x", "ok"),
        case(
            "todo-right",
            &format!("* x{}:abc:\n", "\t".repeat(9)),
            "x",
            "ok",
        ),
        case(
            "todo-right",
            &format!("{}\n", aligned("* 進行", ":a:")),
            "行",
            "ok",
        ),
        case(
            "demote",
            &format!("{}\n", aligned("* TODO 進行", ":a:")),
            "行",
            "ok",
        ),
        case(
            "checkbox",
            &format!("{}\n- [ ] a\n", aligned("* h [/]", ":t:")),
            "] a",
            "ok",
        ),
    ]
}

/// Where the app writes other text than Org, on purpose: the case, what the app writes, and why.
fn exceptions() -> Vec<(Case, &'static str, &'static str)> {
    let tags = "Org aligns tags to its tags column; the app keeps them in the column they were in";
    vec![
        (
            case("todo-left", "* x :a:\n", "x", "ok"),
            "* DONE x :a:\nCLOSED: [2026-11-27 Fri 10:05]\n",
            tags,
        ),
        (
            case("priority-up", "* TODO [#B] x :a:\n", "x", "ok"),
            "* TODO [#A] x :a:\n",
            tags,
        ),
        (
            case("checkbox", "- [ ] long\n  more\n", "more", "error"),
            "- [X] long\n  more\n",
            "Org toggles only from an item's first line; the app from any line of the item",
        ),
    ]
}

fn now() -> Moment {
    Moment {
        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 27).unwrap(),
        time: chrono::NaiveTime::from_hms_opt(10, 5, 0),
        until: None,
    }
}

/// Whether the caret is in a list item with a checkbox.
fn on_box(e: &TextEditor) -> bool {
    let i = e.note.block_holding(e.sel.head);
    let item = i.and_then(|i| e.note.doc().blocks.get(i)).map(|b| &b.kind);
    matches!(item, Some(org_model::BlockKind::ListItem(it)) if it.checkbox.is_some())
}

/// Run each command of `commands` as the page's key for it does, the same key again telling the priority keys so: after each, its status and the text, as `commands.el` writes them.
fn run(commands: &str, text: &str, at: usize) -> String {
    let mut e = TextEditor::new(text);
    e.set_selection(Selection::caret(at));
    let mut steps = Vec::new();
    let mut last = "";
    for command in commands.split(' ') {
        let h = e.heading_at_caret();
        let again = last == command;
        let ok = match (command, h) {
            ("checkbox", _) => !on_box(&e) || e.toggle_checkbox_at_caret(),
            ("todo-right", Some(h)) => {
                e.cycle_todo(h, true, now());
                true
            }
            ("todo-left", Some(h)) => {
                e.cycle_todo(h, false, now());
                true
            }
            ("priority-up", Some(h)) => e.shift_priority(h, true, again),
            ("priority-down", Some(h)) => e.shift_priority(h, false, again),
            ("demote", Some(h)) => e.shift_level(h, true, false),
            ("promote", Some(h)) => e.shift_level(h, false, false),
            ("demote-subtree", Some(h)) => e.shift_level(h, true, true),
            ("promote-subtree", Some(h)) => e.shift_level(h, false, true),
            _ => panic!("{command} has no heading in {text:?}"),
        };
        steps.push(format!("{}\n{}", if ok { "ok" } else { "error" }, e.text()));
        last = command;
    }
    steps.join("\x1e")
}

/// The status of each step of what `run` or `commands.el` wrote.
fn statuses(steps: &str) -> String {
    let status = |s: &str| s.split('\n').next().unwrap_or_default().to_owned();
    steps
        .split('\x1e')
        .map(status)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The text after the last step.
fn last_text(steps: &str) -> &str {
    let last = steps.rsplit('\x1e').next().unwrap_or_default();
    last.split_once('\n').map_or("", |(_, t)| t)
}

#[test]
#[ignore = "compares with Org; make test-org"]
fn emacs_heading_and_checkbox_commands_write_what_org_writes() {
    let emacs = match testkit::emacs::Emacs::find() {
        Ok(e) => e,
        Err(why) => return testkit::skipped("Org commands", &why),
    };
    let mut cases = heading_cases();
    cases.extend(priority_cases());
    cases.extend(level_cases());
    cases.extend(checkbox_cases());
    cases.extend(list_cases());
    cases.extend(tag_cases());
    let named = cases.len();
    let odd = exceptions();
    cases.extend(odd.iter().map(|(c, _, _)| c.clone()));
    let docs: Vec<String> = cases
        .iter()
        .map(|(cmd, text, at, _)| format!("{cmd}\n{}\n{text}", text.find(at).unwrap()))
        .collect();
    let docs: Vec<&str> = docs.iter().map(String::as_str).collect();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/commands.el");
    let (_, theirs) = emacs.run(&script, &docs);
    let mut wrong = Vec::new();
    for ((cmd, text, at, status), org) in cases.iter().zip(&theirs) {
        if statuses(org) != *status {
            let got = statuses(org);
            wrong.push(format!(
                "{cmd} at {at:?} in {text:?}: Org's status {got:?}, expected {status:?}"
            ));
        }
    }
    for ((cmd, text, at, _), org) in cases[..named].iter().zip(&theirs) {
        let ours = run(cmd, text, text.find(at).unwrap());
        if ours != *org {
            wrong.push(format!(
                "{cmd} at {at:?} in {text:?}, after each step:\n ours {ours:?}\n  org {org:?}"
            ));
        }
    }
    for (((cmd, text, at, _), app, why), org) in odd.iter().zip(&theirs[named..]) {
        assert_ne!(
            *app,
            last_text(org),
            "{why}: Org now writes what the app does"
        );
        let ours = run(cmd, text, text.find(at).unwrap());
        assert_eq!(last_text(&ours), *app, "{why}");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
