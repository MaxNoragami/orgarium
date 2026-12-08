//! Statistics cookies for checkboxes and TODO headings write the exact text Org 9.8.13 writes,
//! compared with Emacs, and work standalone as unit tests (including single-step undo and reparse).
use org_model::Moment;
use org_text::{Note, Selection, TextEditor};
use std::path::Path;

type Case = (&'static str, String, &'static str);

fn c(cmd: &'static str, text: &str, at: &'static str) -> Case {
    (cmd, text.to_owned(), at)
}

fn map(cmd: &'static str, at: &'static str, texts: &[&str]) -> Vec<Case> {
    texts.iter().map(|t| c(cmd, t, at)).collect()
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

fn inline_and_element_cases() -> Vec<Case> {
    let mut out = map(
        "checkbox",
        "] a",
        &[
            "* H [fn::[0/1]]\n- [ ] a\n",
            "* H *[0/1]* /[0/1]/ _[0/1]_ +[0/1]+\n- [ ] a\n",
            "* H [fn::/[0/1]/]\n- [ ] a\n",
            "* H [[https://x.org][done [0/1] now]]\n- [ ] a\n",
            "* H ~[0/1]~ =[0/1]=\n- [ ] a\n",
            "* H\n[fn:1] [/]\n- [ ] a\n",
            "* H\n- tag [/] :: body\n  - [ ] a\n",
            "* H\n#+CAPTION: [/]\n- [ ] a\n",
            "* H\n#+CAPTION[short [/]]: long [/]\n- [ ] a\n",
            "* H\n#+CAPTION: [/]\n\n- [ ] a\n",
            "* H\n#+CAPTION: [/]\n#+NAME: tbl\n- [ ] a\n",
            "#+TITLE: T [/]\n- [ ] a\n",
            "* H\n#+begin_verse\n[/] [%]\n#+end_verse\n- [ ] a\n",
            "* H\n- [ ] a\n  #+begin_verse\n  [/]\n  #+end_verse\n",
            "* H\n| [/] |\n- [ ] a\n",
            "* H\n#+begin_src org\n[/]\n#+end_src\n- [ ] a\n",
            "* H\n#+begin_example\n[/]\n#+end_example\n- [ ] a\n",
            "* H\n#+begin_comment\n[/]\n#+end_comment\n- [ ] a\n",
            "* H [/]\n:PROPERTIES:\n:FOO: [/]\n:END:\n- [ ] a\n",
        ],
    );
    out.push(c(
        "checkbox",
        "* H [/]\n- [ ] p [fn::[/]] *[0/2]*\n  - [ ] c1\n  - [ ] c2\n",
        "] c1",
    ));
    out.push(c(
        "checkbox",
        &format!("{}\n- [ ] a\n", aligned("* H [fn::[/]]", ":tag:")),
        "] a",
    ));
    out
}

fn container_cases() -> Vec<Case> {
    let mut out = map(
        "checkbox",
        "] a",
        &[
            "* H [/]\n- [ ] a\n#+begin_quote\n[/]\n- [ ] q1\n- [X] q2\n#+end_quote\n",
            "* H [/]\n- [ ] a\n#+begin_quote\n[/]\n#+end_quote\n",
            "* H [/]\n- [ ] a\n#+begin_center\n[/]\n- [X] c1\n#+end_center\n#+begin_note\n[/]\n- [ ] n1\n#+end_note\n",
            "* H [/]\n- [ ] a\n:NOTES:\n[/]\n- [ ] d1\n- [X] d2\n:END:\n",
            "* H [/]\n- [ ] a\n:NOTES:\n[/]\n:END:\n",
            "* H [/]\n- [ ] a\n:NOTES:\n\n[/]\n\n- [ ] d1\n\n:END:\n",
            "* H [/]\n- [ ] a\n#+BEGIN: clocktable\n[/]\n- [ ] d1\n#+END:\n",
            "* H [/]\n- [ ] a\n:NOTES:\n[/]\n- [ ] d1\n#+begin_quote\n[/]\n- [X] q1\n#+end_quote\n:END:\n",
            "* H [/]\n- [ ] a\n#+begin_quote\n[/]\n- [ ] q1\n:NOTES:\n[/]\n- [X] d1\n:END:\n#+end_quote\n",
            "* H [/]\n- [ ] a\n  para [/]\n",
            "* H [/]\n- [ ] a\n- [ ] p [/]\n  #+begin_quote\n  [/]\n  - [X] q1\n  #+end_quote\n",
            "* H [/]\n- [ ] a\n- plain\n  #+begin_quote\n  [/]\n  - [X] q1\n  #+end_quote\n",
            "* H [/]\n- [ ] a\n#+begin_quote\n[/]\n- [ ] q1\n",
            "Top [/]\n- [ ] a\n#+begin_quote\n[/]\n- [X] q1\n#+end_quote\n:NOTES:\n[/]\n- [ ] d1\n:END:\n* Next [/]\n- [ ] z\n",
        ],
    );
    out.extend(map(
        "checkbox",
        "] q1",
        &[
            "* H [/]\n- [ ] a\n#+begin_quote\n[/]\n- [ ] q1\n- [X] q2\n#+end_quote\n",
            "* H [/]\n- [ ] a\n#+begin_quote\n[/]\n- [ ] q1\n\n\n- [X] q2\n#+end_quote\n",
            "* H [/]\n#+begin_quote\n[/]\n- [ ] q1\n#+end_quote\n:NOTES:\n[/]\n- [X] d1\n:END:\n",
            "* H [/]\n- plain\n  #+begin_quote\n  [/]\n  - [ ] q1\n  #+end_quote\n",
        ],
    ));
    out.extend(map(
        "checkbox",
        "] c1",
        &[
            "* H [/]\n- [ ] p\n  para [/]\n  - [ ] c1\n  - [ ] c2\n",
            "* H [/]\n- [ ] p\n  - [ ] c1\n\n  para [/]\n  - [ ] c2\n",
            "* H [/]\n- [ ] p\n  more [/]\n  - [ ] c1\n",
            "* H [/]\n- [ ] p\n  #+CAPTION: [/]\n  - [ ] c1\n",
            "* H [/]\n- [ ] p [/]\n  - [ ] c1\n  #+begin_quote\n  [/]\n  - [X] q1\n  #+end_quote\n",
            "* H [/]\n- [ ] p [/]\n  - [ ] c1\n  :NOTES:\n  [/]\n  - [X] d1\n  :END:\n",
        ],
    ));
    out.push(c(
        "checkbox",
        "* H [/]\n#+begin_quote\n[/]\n- [ ] q1\n#+begin_center\n[/]\n- [X] q2\n#+end_center\n#+end_quote\n",
        "] q2",
    ));
    out.push(c(
        "checkbox",
        "* H [/]\n- [ ] p\n  - [ ] c1\n    para [/]\n    - [ ] g1\n  - [ ] c2\n",
        "] g1",
    ));
    out
}

fn checkbox_cookie_data_cases() -> Vec<Case> {
    let mut out = map(
        "checkbox",
        "] a",
        &[
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: todo\n:END:\n- [ ] a\n- plain [/]\n  - [ ] b\n",
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: checkbox\n:END:\n- [ ] a\n** DONE sub\n",
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n- [ ] a\n  - [X] a1\n#+begin_quote\n[/]\n- [ ] q\n  - [X] q1\n#+end_quote\n",
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n- [ ] a\n:NOTES:\n[/]\n- [ ] d1\n  - [X] d2\n:END:\n",
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n- [ ] a\n** Sub\n- [X] b\n",
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: mytodo\n:END:\n- [ ] a\n",
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: my-todo\n:END:\n- [ ] a\n",
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: my_todo\n:END:\n- [ ] a\n",
            "* H [%]\n- [ ] a\n- [ ] b\n- [ ] c\n",
        ],
    );
    out.extend(map(
        "checkbox",
        "] c1",
        &[
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: todo recursive\n:END:\n- [ ] p [/]\n  - [ ] c1\n",
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n- [ ] p [/]\n  - [ ] c1\n  - [ ] c2\n    - [X] g1\n",
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: checkbox recursive\n:END:\n- [ ] p [/]\n  - [ ] c1\n  - [ ] c2\n",
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: RECURSIVE\n:END:\n- [ ] p [/]\n  - [ ] c1\n",
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n- plain [/]\n  - [ ] c1\n    - [X] g1\n",
            "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n- [ ] p [/]\n  - [ ] c1\n  #+begin_quote\n  [/]\n  - [X] q1\n  #+end_quote\n",
            "* H [/]\nSCHEDULED: <2026-11-27 Fri>\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n- [ ] p\n  - [ ] c1\n",
            "* P\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n** H [/]\n- [ ] p\n  - [ ] c1\n",
            "#+PROPERTY: COOKIE_DATA recursive\n* H [/]\n- [ ] p\n  - [ ] c1\n",
            ":PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\nTop [/]\n- [ ] p\n  - [ ] c1\n",
            "#+PROPERTY: COOKIE_DATA recursive\nTop [/]\n- [ ] p\n  - [ ] c1\n",
            "* H [/]\n\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n- [ ] p\n  - [ ] c1\n",
        ],
    ));
    out.push(c(
        "checkbox",
        "* H [/]\n:PROPERTIES:\n:COOKIE_DATA: todo\n:END:\n#+begin_quote\n[/]\n- [ ] q1\n#+end_quote\n",
        "] q1",
    ));
    out
}

fn todo_basic_cases() -> Vec<Case> {
    let mut out = map(
        "todo-right",
        "TODO a",
        &[
            "* P [/] [%]\n** TODO a\n** TODO b\n** plain\n",
            "* P [%]\n** TODO a\n** TODO b\n** TODO c\n",
            "* P [/]\nBody [/]\n** TODO a\n",
            "* P [fn::[/]]\n** TODO a\n",
            "* P *[/]*\n** TODO a\n",
            "* P [/] *[%]* [fn::[/]]\n** TODO a\n** DONE b\n",
            "* P [/]\n** TODO a\n** COMMENT TODO b\n** TODO COMMENT c\n",
            "* P [/]\n** TODO a\n** DONE b :ARCHIVE:\n",
            "* P [/]\n** TODO a\nSCHEDULED: <2026-11-27 Fri +1d>\n** DONE b\n",
            "* P [2/2]\n** TODO a\nSCHEDULED: <2026-11-27 Fri +1d>\n** DONE b\n",
            "#+TODO: TODO | DONE\n* P [/]\n** TODO a\nSCHEDULED: <2026-11-27 Fri +1d>\n:PROPERTIES:\n:REPEAT_TO_STATE: DONE\n:END:\n",
            "* P [/]\n** TODO a",
        ],
    );
    out.extend(map(
        "todo-right",
        "TODO g",
        &[
            "* P [/]\n** C [/]\n*** TODO g\n",
            "* P [/]\n** TODO c\n*** TODO g\n",
            "* P [/]\n*** TODO g\n** TODO c\n",
        ],
    ));
    out.extend([
        c("todo-right", "* P [/]\n** TODO a\n** plain\n", "plain"),
        c("todo-right", "* P [/]\n** DONE a\n** TODO b\n", "DONE a"),
        c("todo-right", "* P [%]\n** DONE a\n", "DONE a"),
        c("todo-right", "* TODO P [/]\n** DONE a\n", "TODO P"),
        c("todo-right", "* P [/]\n*** TODO g1\n** TODO c\n*** DONE g2\n", "TODO g1"),
        c("todo-right", "* P [/]\n** TODO c\n*** DONE g\n** DONE d\n", "TODO c"),
        c("todo-right", "#+TODO: NEXT WAIT | DONE CANCELLED\n* P [/] [%]\n** WAIT a\n** CANCELLED b\n** NEXT c\n", "WAIT a"),
        c("todo-left", "* P [1/1]\n** a\nSCHEDULED: <2026-11-27 Fri +1d>\n** DONE b\n", "** a"),
        c("todo-right todo-right todo-right", "* P [/] [%]\n** a\n** TODO b\n", "** a"),
        c("todo-right", &format!("{}\n** TODO a\n** TODO b\n", aligned("* P [/] [%]", ":tag:")), "TODO a"),
        c("todo-right", &format!("{}\n** TODO a\n", aligned("* P [fn::[/]]", ":tag:")), "TODO a"),
        c("todo-right", &format!("{}\n** TODO a\n", aligned("* 進行 [/]", ":tag:")), "TODO a"),
    ]);
    out
}

fn todo_cookie_data_cases() -> Vec<Case> {
    let mut out = map(
        "todo-right",
        "TODO g",
        &[
            "* P [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n** TODO c [/]\n*** TODO g\n*** DONE h\n",
            "* P [/]\n:PROPERTIES:\n:COOKIE_DATA: todo recursive\n:END:\n** C [/]\n*** TODO g\n",
            "* P [/]\n:PROPERTIES:\n:COOKIE_DATA: RECURSIVE\n:END:\n** C [/]\n*** TODO g\n",
            "* P [/]\n:PROPERTIES:\n:COOKIE_DATA: TODO RECURSIVE\n:END:\n** C [/]\n*** TODO g\n",
            "* GP [/]\n** P [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n*** C [/]\n**** TODO g\n",
            "* GP [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n** P [/]\n*** C [/]\n**** TODO g\n",
            "* P [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n** C [/]\n:PROPERTIES:\n:COOKIE_DATA: checkbox\n:END:\n*** TODO g\n",
            "* P [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n** C [/]\n:PROPERTIES:\n:COOKIE_DATA: todo\n:END:\n*** TODO g\n",
            "* GP [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n** P [/]\n:PROPERTIES:\n:COOKIE_DATA: checkbox\n:END:\n*** C [/]\n**** TODO g\n",
            "* GP [/]\n** P [/]\n:PROPERTIES:\n:COOKIE_DATA: checkbox recursive\n:END:\n*** TODO g\n",
            "#+PROPERTY: COOKIE_DATA recursive\n* P [/]\n** C [/]\n*** TODO g\n",
            ":PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n* P [/]\n** C [/]\n*** TODO g\n",
            "#+PROPERTY: COOKIE_DATA recursive\n* GP [/]\n** P [/]\n:PROPERTIES:\n:COOKIE_DATA:\n:END:\n*** C [/]\n**** TODO g\n",
            "* P [/]\n:PROPERTIES:\n:COOKIE_DATA: todo\n:COOKIE_DATA+: recursive\n:END:\n** C [/]\n*** TODO g\n",
            "* GP [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n** P [/]\n*** C [/]\n:PROPERTIES:\n:COOKIE_DATA+: todo\n:END:\n**** TODO g\n",
            "#+PROPERTY: COOKIE_DATA todo\n#+PROPERTY: COOKIE_DATA+ recursive\n* P [/]\n** C [/]\n*** TODO g\n",
            "* P [/]\n:PROPERTIES:\n:COOKIE_DATA: nonrecursive\n:END:\n** C [/]\n*** TODO g\n",
            "* P [/]\n:PROPERTIES:\n:COOKIE_DATA: my-recursive\n:END:\n** C [/]\n*** TODO g\n",
            "* P [/]\n:PROPERTIES:\n:COOKIE_DATA: my_recursive\n:END:\n** C [/]\n*** TODO g\n",
        ],
    );
    out.extend(map(
        "todo-right",
        "TODO a",
        &[
            "* P [/]\n:PROPERTIES:\n:COOKIE_DATA: checkbox\n:END:\n** TODO a\n",
            "* P [/]\n:PROPERTIES:\n:COOKIE_DATA: CHECKBOX\n:END:\n** TODO a\n",
            "* P [/]\n:PROPERTIES:\n:COOKIE_DATA: todo\n:END:\n** TODO a\n",
        ],
    ));
    out.push(c(
        "todo-right",
        "* GP [/]\n** P [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n*** TODO c\n**** DONE g\n",
        "TODO c",
    ));
    out
}

fn all_cases() -> Vec<Case> {
    let mut cases = inline_and_element_cases();
    cases.extend(container_cases());
    cases.extend(checkbox_cookie_data_cases());
    cases.extend(todo_basic_cases());
    cases.extend(todo_cookie_data_cases());
    cases
}

fn run(commands: &str, text: &str, at: usize) -> String {
    let mut e = TextEditor::new(text);
    e.set_selection(Selection::caret(at));
    let mut steps = Vec::new();
    for command in commands.split(' ') {
        match command {
            "checkbox" => assert!(e.toggle_checkbox_at_caret(), "toggle failed in {text:?}"),
            "todo-right" => {
                let h = e.heading_at_caret().expect("heading");
                e.cycle_todo(h, true, now());
            }
            "todo-left" => {
                let h = e.heading_at_caret().expect("heading");
                e.cycle_todo(h, false, now());
            }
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
fn emacs_statistics_cookies_write_what_org_writes() {
    let emacs = match testkit::emacs::Emacs::find() {
        Ok(e) => e,
        Err(why) => return testkit::skipped("Org statistics cookies", &why),
    };
    let cases = all_cases();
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
fn cookies_update_in_one_undo_step_without_emacs() {
    let before = "* H [fn::[0/1]]\n- [ ] a\n#+begin_quote\n[/]\n- [X] q1\n#+end_quote\n:NOTES:\n[/]\n- [ ] d1\n:END:\n";
    let mut e = TextEditor::new(before);
    assert!(e.toggle_checkbox(1));
    assert_eq!(
        e.text(),
        "* H [fn::[2/3]]\n- [X] a\n#+begin_quote\n[1/1]\n- [X] q1\n#+end_quote\n:NOTES:\n[0/1]\n- [ ] d1\n:END:\n"
    );
    assert!(e.undo());
    assert_eq!(e.text(), before);

    let todo_before =
        "* GP [/]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n** P [/]\n*** TODO a\n";
    let mut e = TextEditor::new(todo_before);
    e.set_todo(3, Some("DONE"), now());
    assert_eq!(
        e.text(),
        "* GP [1/1]\n:PROPERTIES:\n:COOKIE_DATA: recursive\n:END:\n** P [1/1]\n*** DONE a\nCLOSED: [2026-11-27 Fri 10:05]\n"
    );
    assert!(e.undo());
    assert_eq!(e.text(), todo_before);

    // Same-state set_todo still updates stale parent cookie, matching Org.
    let mut e = TextEditor::new("* P [/]\n** TODO a\n");
    e.set_todo(1, Some("TODO"), now());
    assert_eq!(e.text(), "* P [0/1]\n** TODO a\n");
}

#[test]
fn statistics_cookies_reparse_matches_fresh_note_on_all_cases() {
    for (cmd, text, at) in all_cases() {
        let _ = run(cmd, &text, text.find(at).unwrap());
    }
}
