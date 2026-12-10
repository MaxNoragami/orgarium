use runtime::{copy_free, free_name, new_ids};
use std::fs;

#[test]
fn a_taken_name_gets_the_first_free_number_before_a_file_s_extension() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    fs::write(d.join("plan.org"), "").unwrap();
    fs::write(d.join("plan 2.org"), "").unwrap();
    fs::create_dir(d.join("v1.2")).unwrap();
    for (from, free) in [
        ("plan.org", "plan 3.org"),
        ("v1.2", "v1.2 2"),
        ("new.org", "new.org"),
    ] {
        assert_eq!(free_name(d, &d.join(from)).unwrap(), d.join(free), "{from}");
    }
    let made = copy_free(&d.join("plan.org"), d, None).unwrap();
    assert_eq!(
        made.to,
        d.join("plan 3.org"),
        "a copy takes it as it makes it"
    );
}

#[test]
fn a_copied_note_gets_new_ids_and_keeps_every_other_line() {
    let text = "#+title: T\r\n:PROPERTIES:\r\n:ID: a\r\n:END:\n* H\n  :properties:\n  :id:   b\n  :END:\nThe :ID: here stays.\n";
    let copy = new_ids(text);
    let (old, new): (Vec<_>, Vec<_>) = text.lines().zip(copy.lines()).partition(|(a, b)| a == b);
    let changed: Vec<_> = new.iter().map(|(a, _)| a.trim()).collect();
    assert_eq!(changed, [":ID: a", ":id:   b"]);
    assert_eq!(old.len(), 7);
    for (_, line) in new {
        let (key, id) = line.trim().split_once(' ').unwrap();
        assert!(key.eq_ignore_ascii_case(":ID:") && uuid_like(id), "{line}");
    }
    assert_eq!(copy.matches("\r\n").count(), 3, "line ends kept");
    assert!(copy.contains("\n  :id: "), "indent and key kept");
}

fn uuid_like(id: &str) -> bool {
    id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

#[test]
fn a_folder_copies_with_all_it_holds_under_a_free_name() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    fs::create_dir_all(d.join("a/deep")).unwrap();
    fs::write(d.join("a/deep/n.org"), ":PROPERTIES:\n:ID: x\n:END:\n").unwrap();
    fs::write(d.join("a/pic.png"), [0xff, 0x00]).unwrap();
    fs::create_dir(d.join("b")).unwrap();
    let mut made = copy_free(&d.join("a"), &d.join("b"), None).unwrap();
    made.files.sort();
    assert_eq!(made.to, d.join("b/a"));
    assert_eq!(made.folders.len(), 2, "{made:?}");
    assert_eq!(
        made.files,
        [d.join("b/a/deep/n.org"), d.join("b/a/pic.png")]
    );
    assert_eq!(fs::read(d.join("b/a/pic.png")).unwrap(), [0xff, 0x00]);
    let note = fs::read_to_string(d.join("b/a/deep/n.org")).unwrap();
    assert!(note.starts_with(":PROPERTIES:\n:ID: ") && !note.contains(":ID: x"));
    let again = copy_free(&d.join("a"), &d.join("b"), None).unwrap();
    assert_eq!(again.to, d.join("b/a 2"), "never over a name taken");
}

#[test]
fn a_copy_s_relative_links_still_reach_what_they_reached() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    fs::create_dir_all(d.join("src/a")).unwrap();
    fs::create_dir(d.join("dst")).unwrap();
    let links = "[[file:../out.org][Out]] and [[file:sib.org][Sib]]\n";
    fs::write(d.join("src/a/n.org"), links).unwrap();
    fs::write(d.join("src/a/sib.org"), "").unwrap();
    copy_free(&d.join("src/a"), &d.join("dst"), None).unwrap();
    let copy = fs::read_to_string(d.join("dst/a/n.org")).unwrap();
    assert_eq!(
        copy, "[[file:../../src/out.org][Out]] and [[file:sib.org][Sib]]\n",
        "a link out of the copy reaches the same note; one inside reaches the copy's"
    );
}
