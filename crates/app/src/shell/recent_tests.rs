//! The recent notes: a note opens again where it was left, and only opening one moves it first.
use super::Shell;
use super::nav_tests::{B, chain};
use super::registry::{recent_for_test, set_recent_file_for_test};
use super::tests::{app, caret, follow, open, real, watch_changed};
use gpui::{Entity, VisualTestContext};
use runtime::{CanonicalPath, RecentNotes, load_recent};
use std::fs;
use std::path::PathBuf;

fn recent(cx: &mut VisualTestContext) -> Vec<(PathBuf, usize)> {
    cx.update(|_, cx| recent_for_test(cx).0)
        .into_iter()
        .map(|n| (n.path, n.caret))
        .collect()
}

fn put_caret(shell: &Entity<Shell>, at: usize, cx: &mut VisualTestContext) {
    let page = shell.read_with(cx, |s, _| s.page.clone());
    page.update(cx, |p, cx| p.set_caret(at, cx));
}

#[test]
fn a_note_left_by_a_link_keeps_its_caret_and_a_link_back_opens_it_there() {
    let dir = tempfile::tempdir().unwrap();
    let [a, b, ..] = chain(&real(&dir));
    fs::write(&b, format!("{B}[[file:a.org][to a]]\n")).unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, a.clone());
    let in_a = follow(&shell, cx, "to b");
    cx.run_until_parked();
    assert_eq!(recent(cx), [(b.clone(), 0), (a.clone(), in_a)]);

    follow(&shell, cx, "to a");
    cx.run_until_parked();
    assert_eq!(
        caret(&shell, cx),
        in_a,
        "a link with no heading opens the note where it was left"
    );
    assert_eq!(recent(cx)[0], (a, in_a));
}

#[test]
fn a_reload_from_disk_keeps_the_caret_without_moving_the_note_first() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let (a, b) = (root.join("a.org"), root.join("b.org"));
    fs::write(&a, "alpha\n").unwrap();
    fs::write(&b, "beta\n").unwrap();
    let mut app = app();
    let (shell, cx) = open(&mut app, a.clone());
    put_caret(&shell, 3, cx);
    cx.update(|_, cx| crate::open_or_focus(CanonicalPath::resolve(&b).unwrap(), cx));
    cx.run_until_parked();
    assert_eq!(recent(cx), [(b.clone(), 0), (a.clone(), 0)]);

    fs::write(&a, "new line\nalpha\n").unwrap();
    watch_changed(&shell, cx, &a);
    let moved = "new line\n".len() + 3;
    assert_eq!(caret(&shell, cx), moved);
    assert_eq!(recent(cx), [(b, 0), (a, moved)]);
}

#[test]
fn a_note_opened_with_no_caret_opens_where_it_was_left() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let a = root.join("a.org");
    fs::write(&a, "0123456789\n").unwrap();
    let recent_file = root.join("recent");
    fs::write(&recent_file, format!("7\t{}\n", a.display())).unwrap();
    let app = app();
    app.update(|cx| {
        crate::init(cx);
        set_recent_file_for_test(recent_file.clone(), cx);
        crate::open_or_focus(CanonicalPath::resolve(&a).unwrap(), cx);
    });
    app.run_until_parked();
    let at = app.update(|cx| {
        let win = cx.windows()[0].downcast::<Shell>().unwrap();
        win.read_with(cx, |s, cx| s.caret(cx)).unwrap()
    });
    assert_eq!(at, 7);
}

#[test]
fn a_list_that_does_not_read_is_never_written_over() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let a = root.join("a.org");
    fs::write(&a, "alpha\n").unwrap();
    let recent_file = root.join("recent");
    let broken = b"0\t/a.org\n\xff\xfe\n";
    fs::write(&recent_file, broken).unwrap();
    let mut app = app();
    app.update(|cx| set_recent_file_for_test(recent_file.clone(), cx));
    let (shell, cx) = open(&mut app, a);
    assert!(load_recent(&recent_file).is_err());
    shell.update(cx, |s, cx| s.request_quit(cx));
    cx.run_until_parked();
    assert_eq!(fs::read(&recent_file).unwrap(), broken);
}

#[test]
fn a_launch_with_no_notes_takes_the_newest_recent_note_still_there() {
    let dir = tempfile::tempdir().unwrap();
    let root = real(&dir);
    let (a, gone) = (root.join("a.org"), root.join("gone.org"));
    fs::write(&a, "alpha\n").unwrap();
    let mut list = RecentNotes::default();
    assert_eq!(crate::latest_note(&list), None);
    list.opened(&a, 0);
    list.opened(&gone, 0);
    assert_eq!(crate::latest_note(&list).unwrap().as_path(), a);
}
