//! A symbolic link to a note and the note are one note: saving writes the note, and the history knows them as one.
use super::history::Step;
use super::nav_tests::{path, stacks};
use super::tests::{app, caret, cmd, follow, open, real, step_key, text};
use std::{fs, path::Path, path::PathBuf};

/// Notes a and b in `dir` with the texts given, and `alias.org` linking to a; `None` where symbolic links cannot be made.
fn with_alias(dir: &Path, a_text: &str, b_text: &str) -> Option<(PathBuf, PathBuf, PathBuf)> {
    let (a, b, alias) = (dir.join("a.org"), dir.join("b.org"), dir.join("alias.org"));
    fs::write(&a, a_text).unwrap();
    fs::write(&b, b_text).unwrap();
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&a, &alias);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(&a, &alias);
    #[cfg(not(any(unix, windows)))]
    let made: std::io::Result<()> = Err(std::io::ErrorKind::Unsupported.into());
    if let Err(e) = made {
        testkit::skipped("a note behind a symbolic link", &e.to_string());
        return None;
    }
    Some((a, b, alias))
}

#[test]
fn an_alias_opens_saves_and_is_visited_as_its_note_and_the_alias_stays() {
    let dir = tempfile::tempdir().unwrap();
    let own = "[[file:alias.org][me]] and [[file:b.org][b]].\n";
    let to_alias = "Go [[file:alias.org][alias]].\n";
    let Some((a, b, alias)) = with_alias(&real(&dir), own, to_alias) else {
        return;
    };
    let is_link = || fs::symlink_metadata(&alias).unwrap().is_symlink();
    let mut app = app();
    let (shell, cx) = open(&mut app, alias.clone());
    assert_eq!(path(&shell, cx), a, "the alias opens its note");
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("!");
    cx.simulate_keystrokes(&cmd("s"));
    assert!(is_link(), "saving through it keeps the alias");
    assert_eq!(fs::read_to_string(&a).unwrap(), format!("{own}!"));

    follow(&shell, cx, "file:b.org");
    assert_eq!(path(&shell, cx), b);
    follow(&shell, cx, "alias");
    assert_eq!(
        path(&shell, cx),
        a,
        "a link through the alias visits its note"
    );
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("?");
    cx.simulate_keystrokes(step_key(Step::Back));
    assert!(is_link(), "leaving it keeps the alias");
    assert_eq!(fs::read_to_string(&a).unwrap(), format!("{own}!?"));
    assert_eq!(stacks(&shell, cx), (vec![a.clone()], vec![a.clone()]));

    cx.simulate_keystrokes(step_key(Step::Forward));
    let forward = stacks(&shell, cx);
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.update(cx, |p, cx| p.set_caret(0, cx));
    cx.simulate_keystrokes(&cmd("enter"));
    assert_eq!((path(&shell, cx), caret(&shell, cx)), (a, 0));
    assert_eq!(text(&shell, cx), format!("{own}!?"));
    assert_eq!(
        stacks(&shell, cx),
        forward,
        "a link to its own alias is no visit"
    );
}
