//! A symbolic link to a note and the note are one note: saving writes the note, and the history knows them as one.
use super::history::Step;
use super::nav_tests::{A, B, path, stacks};
use super::tests::{app, caret, cmd, open, real, step_key, text};
use std::{fs, path::Path, path::PathBuf};

/// Notes a and b in `dir`, and `alias.org` linking to a; `None` where symbolic links cannot be made.
fn with_alias(dir: &Path, b: &str) -> Option<(PathBuf, PathBuf, PathBuf)> {
    let (a, pb, alias) = (dir.join("a.org"), dir.join("b.org"), dir.join("alias.org"));
    fs::write(&a, A).unwrap();
    fs::write(&pb, b).unwrap();
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&a, &alias);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(&a, &alias);
    #[cfg(not(any(unix, windows)))]
    let made: std::io::Result<()> = Err(std::io::ErrorKind::Unsupported.into());
    if let Err(e) = made {
        eprintln!("SKIPPED: symbolic links: {e}");
        return None;
    }
    Some((a, pb, alias))
}

#[test]
fn saving_through_an_alias_writes_its_note_and_keeps_the_alias() {
    let dir = tempfile::tempdir().unwrap();
    let Some((a, _, alias)) = with_alias(&real(&dir), B) else {
        return;
    };
    let mut app = app();
    let (shell, cx) = open(&mut app, alias.clone());
    assert_eq!(path(&shell, cx), a, "the alias opens its note");
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("!");
    cx.simulate_keystrokes(&cmd("s"));
    assert!(
        fs::symlink_metadata(&alias).unwrap().is_symlink(),
        "the alias stays"
    );
    assert_eq!(fs::read_to_string(&a).unwrap(), format!("{A}!"));
}

#[test]
fn a_link_through_an_alias_is_a_visit_to_its_note() {
    let dir = tempfile::tempdir().unwrap();
    let to_alias = "Go [[file:alias.org][alias]].\n";
    let Some((a, b, alias)) = with_alias(&real(&dir), to_alias) else {
        return;
    };
    let mut app = app();
    let (shell, cx) = open(&mut app, b.clone());
    super::tests::follow(&shell, cx, "alias");
    assert_eq!(path(&shell, cx), a);
    cx.simulate_keystrokes(&cmd("end"));
    cx.simulate_input("!");
    cx.simulate_keystrokes(step_key(Step::Back));
    assert!(
        fs::symlink_metadata(&alias).unwrap().is_symlink(),
        "the alias stays"
    );
    assert_eq!(fs::read_to_string(&a).unwrap(), format!("{A}!"));
    assert_eq!(stacks(&shell, cx), (vec![], vec![a]));
}

#[test]
fn a_link_to_its_own_alias_at_the_caret_changes_no_history() {
    let dir = tempfile::tempdir().unwrap();
    let Some((a, _, _)) = with_alias(&real(&dir), B) else {
        return;
    };
    let own = "[[file:alias.org][me]] and [[file:b.org][b]].\n";
    fs::write(&a, own).unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, a.clone());
    super::tests::follow(&shell, cx, "b");
    cx.simulate_keystrokes(step_key(Step::Back));
    let forward = stacks(&shell, cx);
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.update(cx, |p, cx| p.set_caret(0, cx));
    cx.simulate_keystrokes(&cmd("enter"));
    assert_eq!((path(&shell, cx), caret(&shell, cx)), (a, 0));
    assert_eq!(text(&shell, cx), own);
    assert_eq!(stacks(&shell, cx), forward, "the alias is the same note");
}
