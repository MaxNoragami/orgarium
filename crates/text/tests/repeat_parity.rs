//! Repeating tasks marked done write the exact text Org 9.8.13 writes, compared with Emacs,
//! and also work standalone as unit tests (including single-step undo and incremental reparse).
use org_model::Moment;
use org_text::{Note, Selection, TextEditor};
use std::path::Path;

type Case = (&'static str, String, &'static str);

fn c(cmd: &'static str, text: &str, at: &'static str) -> Case {
    (cmd, text.to_owned(), at)
}

fn r(text: &str) -> Case {
    c("todo-right", text, "Task")
}

fn aligned(head: &str, tags: &str) -> String {
    let pad = 77usize
        .saturating_sub(org_syntax::width(head) + tags.len())
        .max(1);
    format!("{head}{}{tags}", " ".repeat(pad))
}

fn now() -> Moment {
    Moment {
        date: chrono::NaiveDate::from_ymd_opt(2026, 11, 27).unwrap(),
        time: chrono::NaiveTime::from_hms_opt(10, 5, 0),
        until: None,
    }
}

fn repeater_step_cases() -> Vec<Case> {
    [
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        "* TODO Task\nSCHEDULED: <2026-11-01 Sun ++1w>\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri ++1w>\n",
        "* TODO Task\nSCHEDULED: <2026-12-05 Sat ++1w>\n",
        "* TODO Task\nSCHEDULED: <2026-11-01 Sun .+1w>\n",
        "* TODO Task\nSCHEDULED: <2026-12-05 Sat .+1w>\n",
        "* TODO Task\nSCHEDULED: <2027-01-31 Sun +1m>\n",
        "* TODO Task\nSCHEDULED: <2026-08-31 Mon ++1m>\n",
        "* TODO Task\nSCHEDULED: <2024-02-29 Thu +1y>\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri 09:00 +2h>\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri 09:00 .+2h>\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri 05:00 ++2h>\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri 10:05 ++2h>\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri 11:00 ++2h>\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri 09:00-10:30 +2h>\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri 09:00-10:30 .+2h>\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri 23:00-23:30 +2h>\n",
        "* TODO Task\nSCHEDULED: <2026-11-20 Fri 09:00 .+1d>\n",
        "* TODO Task\nSCHEDULED: <2026-11-20 Fri 09:00-10:30 +1d>\n",
        "* TODO Task\nDEADLINE: <2026-11-27 Fri +1w --2d>\n",
        "* TODO Task\nDEADLINE: <2026-11-27 Fri --2d +1w>\n",
        "* TODO Task\nDEADLINE: <2026-11-27 Fri +1w -2d>\n",
        "* TODO Task\nDEADLINE: <2026-11-27 Fri -2d +1w>\n",
        "* TODO Task\nSCHEDULED: <2026-11-25 Wed .+2d/3d>\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri 9:00 +2h>\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri +0d>\n",
    ]
    .into_iter()
    .map(r)
    .collect()
}

fn scope_and_planning_cases() -> Vec<Case> {
    [
        "* TODO Task\nDEADLINE: <2026-12-01 Tue +1m> SCHEDULED: <2026-11-25 Wed>\n",
        "* TODO Task\nDEADLINE: <2026-12-01 Tue> SCHEDULED: <2026-11-27 Fri +1d>\n",
        "* TODO Task\nDEADLINE: <2026-12-01 Tue +1w> SCHEDULED: <2026-11-27 Fri +1d>\n",
        "* TODO Task\nCLOSED: [2026-11-20 Fri 08:00] SCHEDULED: <2026-11-27 Fri +1d>\n",
        "* TODO Task\nSCHEDULED: <2026-11-25 Wed>\nMeet <2026-11-27 Fri +1d>\n",
        "* TODO Task\nBody <2026-11-27 Fri +2d> and [2026-11-27 Fri +2d]\n",
        "* TODO Task <2026-11-27 Fri +1w>\n",
        "* TODO Task\n- item <2026-11-27 Fri +1d>\n#+begin_quote\n<2026-11-27 Fri +2d>\n#+end_quote\n| <2026-11-27 Fri +3d> |\n",
        "* TODO Task\n<2026-11-27 Fri +1w>--<2026-11-29 Sun>\n",
        "* TODO Task\n<2026-11-27 Fri +1w>--<2026-11-29 Sun +1w>\n",
        "* TODO Task\n:PROPERTIES:\n:WHEN: <2026-11-27 Fri +1d>\n:END:\n",
        "* TODO Task\n:NOTES:\n<2026-11-27 Fri +1d>\n:END:\n",
        "* TODO Task\n#+begin_verse\n<2026-11-27 Fri +1d>\n#+end_verse\n",
        "* TODO Task\n** TODO Child\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        "* TODO Task\n#+begin_src org\n<2026-11-27 Fri +1d>\n#+end_src\n",
        "* TODO Task\n# <2026-11-27 Fri +1d>\n",
        "* TODO Task\n~<2026-11-27 Fri +1d>~\n",
        "* TODO Task\n*bold <2026-11-27 Fri +1d>*\n",
        "* TODO Task\n[[https://example.org][due <2026-11-27 Fri +2d>]]\n",
        "* TODO Task\n<%%(diary-float t 4 2)>\n",
    ]
    .into_iter()
    .map(r)
    .collect()
}

fn state_and_logging_cases() -> Vec<Case> {
    let mut out: Vec<Case> = [
        "#+TODO: TODO NEXT WAIT | DONE\n* WAIT Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        "#+TODO: TODO NEXT WAIT | DONE\n* WAIT Task\nSCHEDULED: <2026-11-27 Fri +1d>\n:PROPERTIES:\n:REPEAT_TO_STATE: NEXT\n:END:\n",
        "#+TODO: TODO(t) NEXT(n) WAIT(w) | DONE(d)\n* WAIT Task\nSCHEDULED: <2026-11-27 Fri +1d>\n:PROPERTIES:\n:REPEAT_TO_STATE: NEXT\n:END:\n",
        "#+TODO: TODO NEXT | DONE\n* NEXT Task\nSCHEDULED: <2026-11-27 Fri +1d>\n:PROPERTIES:\n:REPEAT_TO_STATE: BOGUS\n:END:\n",
        "#+TODO: A B | C\n#+TODO: D E | F\n* E Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        "#+TYP_TODO: Alice Bob | DONE\n* Bob Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        "#+TODO: IN_PROGRESS | COMPLETED_OK\n* IN_PROGRESS Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        "* DONE Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        "#+TODO: TODO | DONE CANCELLED\n* DONE Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        "#+STARTUP: logdrawer\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        "#+STARTUP: LOGDRAWER\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        "#+STARTUP: logdrawer\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n:LOGBOOK:\n- State \"DONE\"       from \"TODO\"       [2026-11-26 Thu 10:05]\n:END:\nBody\n",
        "#+STARTUP: logdrawer nologstatesreversed\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n:LOGBOOK:\n- State \"DONE\"       from \"TODO\"       [2026-11-26 Thu 10:05]\n:END:\n",
        "#+STARTUP: logdrawer\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n:LOGBOOK:\n:END:\nBody\n",
        "#+STARTUP: logdrawer\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\nBody\n:LOGBOOK:\n- old\n:END:\n",
        "#+STARTUP: logdrawer\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n:logbook:\n- old\n:end:\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n:PROPERTIES:\n:ID: abc\n:LAST_REPEAT: [2026-11-20 Fri 09:00]\n:END:\nBody\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n:PROPERTIES:\n:LOG_INTO_DRAWER: NOTES\n:END:\n",
        "* Parent\n:PROPERTIES:\n:LOG_INTO_DRAWER: t\n:END:\n** TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        ":PROPERTIES:\n:LOG_INTO_DRAWER: t\n:END:\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        "#+PROPERTY: LOG_INTO_DRAWER t\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        "#+STARTUP: logdrawer\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n:PROPERTIES:\n:LOG_INTO_DRAWER: nil\n:END:\n",
        "#+STARTUP: nologrepeat\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        "#+STARTUP: nologrepeat\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\nCLOCK: [2026-11-27 Fri 09:00]--[2026-11-27 Fri 10:00] =>  1:00\n",
        "#+STARTUP: nologrepeat\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n:LOGBOOK:\nCLOCK: [2026-11-27 Fri 09:00]--[2026-11-27 Fri 10:00] =>  1:00\n:END:\n",
        "#+STARTUP: nologrepeat\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n:PROPERTIES:\n:LOGGING: logrepeat\n:END:\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n:PROPERTIES:\n:LOGGING: nologrepeat\n:END:\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n\nBody\n",
        "#+STARTUP: logdrawer\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n\nBody\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n* Next\n",
        "#+STARTUP: logdrawer\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n* Next\n",
        "* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>",
        "#+STARTUP: logdrawer\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>",
    ]
    .into_iter()
    .map(r)
    .collect();
    let tagged = format!(
        "#+TODO: NEXT WAIT | DONE\n{}\nSCHEDULED: <2026-11-27 Fri +1d>\n",
        aligned("* WAIT Task", ":a:")
    );
    out.extend([
        c(
            "todo-left",
            "* Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
            "Task",
        ),
        c("todo-right", &tagged, "Task"),
        c(
            "todo-right todo-right",
            "* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\nBody\n",
            "Task",
        ),
        c(
            "todo-right todo-right",
            "#+STARTUP: logdrawer\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\nBody\n",
            "Task",
        ),
        c(
            "todo-right todo-right",
            "#+STARTUP: nologstatesreversed\n* TODO Task\nSCHEDULED: <2026-11-27 Fri +1d>\n",
            "Task",
        ),
    ]);
    out
}

fn run(commands: &str, text: &str, at: usize) -> String {
    let mut e = TextEditor::new(text);
    e.set_selection(Selection::caret(at));
    let mut steps = Vec::new();
    for command in commands.split(' ') {
        let h = e.heading_at_caret().expect("heading");
        match command {
            "todo-right" => e.cycle_todo(h, true, now()),
            "todo-left" => e.cycle_todo(h, false, now()),
            _ => panic!("unknown command {command}"),
        }
        assert_eq!(
            e.note.doc(),
            Note::new(e.text()).doc(),
            "incremental reparse mismatch after {command} in {text:?}"
        );
        steps.push(format!("ok\n{}", e.text()));
    }
    steps.join("\x1e")
}

#[test]
#[ignore = "compares with Org; make test-org"]
fn emacs_repeating_tasks_write_what_org_writes() {
    let emacs = match testkit::emacs::Emacs::find() {
        Ok(e) => e,
        Err(why) => return testkit::skipped("Org repeating tasks", &why),
    };
    let mut cases = repeater_step_cases();
    cases.extend(scope_and_planning_cases());
    cases.extend(state_and_logging_cases());
    let docs: Vec<String> = cases
        .iter()
        .map(|(cmd, text, at)| format!("{cmd}\n{}\n{text}", text.find(at).unwrap()))
        .collect();
    let docs: Vec<&str> = docs.iter().map(String::as_str).collect();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/commands.el");
    let (_, theirs) = emacs.run(&script, &docs);
    let mut wrong = Vec::new();
    for ((cmd, text, at), org) in cases.iter().zip(&theirs) {
        let ours = run(cmd, text, text.find(at).unwrap());
        if ours != *org {
            wrong.push(format!(
                "{cmd} at {at:?} in {text:?}:\n ours {ours:?}\n  org {org:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn repeating_task_is_one_undo_step_and_updates_without_emacs() {
    let before = "#+STARTUP: logdrawer\n* TODO Pay\nDEADLINE: <2026-12-01 Tue +1m> SCHEDULED: <2026-11-25 Wed>\nBody\n";
    let mut e = TextEditor::new(before);
    e.set_todo(1, Some("DONE"), now());
    assert_eq!(
        e.text(),
        "#+STARTUP: logdrawer\n* TODO Pay\nDEADLINE: <2027-01-01 Fri +1m>\n:PROPERTIES:\n:LAST_REPEAT: [2026-11-27 Fri 10:05]\n:END:\n:LOGBOOK:\n- State \"DONE\"       from \"TODO\"       [2026-11-27 Fri 10:05]\n:END:\nBody\n"
    );
    assert!(e.undo());
    assert_eq!(e.text(), before);
}

#[test]
fn repeating_task_reparse_matches_fresh_note_on_all_cases() {
    let mut cases = repeater_step_cases();
    cases.extend(scope_and_planning_cases());
    cases.extend(state_and_logging_cases());
    for (cmd, text, at) in &cases {
        let _ = run(cmd, text, text.find(at).unwrap());
    }
}
