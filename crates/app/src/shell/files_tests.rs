//! File operations.
use notebook::{check_name, renamed_path};
use runtime::{
    create_folder, create_named_note, create_untitled_note, rename_no_overwrite, to_trash,
};
use std::fs;
use std::path::Path;

#[test]
fn a_name_must_do_on_every_os() {
    assert_eq!(check_name("  Plans  "), Ok("Plans"));
    assert_eq!(check_name("q1.review"), Ok("q1.review"));
    for bad in [
        "", " ", ".", "..", "a/b", r"a\b", "a:b", "what?", "a*", "<a>", "a|b", "\"a\"", "end.",
        "a\tb",
    ] {
        assert!(check_name(bad).is_err(), "{bad:?}");
    }
    for kept in ["CON", "nul.org", "Com1", "lpt9.txt"] {
        assert!(check_name(kept).is_err(), "Windows keeps {kept:?}");
    }
    assert_eq!(
        check_name("console"),
        Ok("console"),
        "only the whole name before a dot"
    );
}

#[test]
fn a_note_keeps_its_org_and_a_folder_takes_the_name_as_it_is() {
    let note = Path::new("/n/work/plan.org");
    assert_eq!(
        renamed_path(note, "Q1 plan", true).unwrap(),
        Path::new("/n/work/Q1 plan.org")
    );
    assert_eq!(
        renamed_path(note, "q1.ORG", true).unwrap(),
        Path::new("/n/work/q1.ORG")
    );
    let folder = Path::new("/n/work/meetings");
    assert_eq!(
        renamed_path(folder, "calls", false).unwrap(),
        Path::new("/n/work/calls")
    );
    assert!(renamed_path(note, "a/b", true).is_err());
}

#[test]
fn a_rename_never_goes_over_a_file_but_may_change_only_the_case() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.org"), dir.path().join("b.org"));
    fs::write(&a, "a").unwrap();
    fs::write(&b, "b").unwrap();
    let err = rename_no_overwrite(&a, &b).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&b).unwrap(), "b", "b is as it was");
    rename_no_overwrite(&a, &dir.path().join("A.org")).unwrap();
    assert_eq!(fs::read_to_string(dir.path().join("A.org")).unwrap(), "a");
}

#[test]
fn a_new_note_takes_the_first_free_name_with_a_matching_title() {
    let dir = tempfile::tempdir().unwrap();
    let (first, first_text) = create_untitled_note(dir.path()).unwrap();
    let (second, second_text) = create_untitled_note(dir.path()).unwrap();
    assert_eq!(first, dir.path().join("Untitled.org"));
    assert_eq!(second, dir.path().join("Untitled 2.org"));
    assert_eq!(first_text, "#+title: Untitled\n\n");
    assert_eq!(second_text, "#+title: Untitled 2\n\n");
    assert_eq!(fs::read_to_string(&first).unwrap(), "#+title: Untitled\n\n");
    let (named, text) = create_named_note(dir.path(), "Sprint plan").unwrap();
    assert_eq!(named, dir.path().join("Sprint plan.org"));
    assert_eq!(text, "#+title: Sprint plan\n\n");
    assert!(
        create_named_note(dir.path(), "Sprint plan").is_err(),
        "never overwrites an existing note"
    );
}

#[test]
fn a_new_folder_takes_the_first_free_name_past_a_file_of_that_name() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Untitled folder"), "").unwrap();
    let made = create_folder(dir.path()).unwrap();
    assert_eq!(made, dir.path().join("Untitled folder 2"));
    assert!(made.is_dir());
}

#[test]
fn the_trash_a_test_gives_takes_a_file_or_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let note = dir.path().join("a.org");
    fs::write(&note, "a").unwrap();
    to_trash(&note, Some(&bin)).unwrap();
    assert!(!note.exists() && bin.join("a.org").exists());
    let folder = dir.path().join("old");
    fs::create_dir(&folder).unwrap();
    to_trash(&folder, Some(&bin)).unwrap();
    assert!(!folder.exists() && bin.join("old").is_dir());
}
