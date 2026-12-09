//! The trail of screens on its own: what each move keeps behind and ahead.
use super::history::{Screen, Step, Trail, Visit};
use runtime::CanonicalPath;

fn note_path(name: &str) -> CanonicalPath {
    CanonicalPath::resolve(std::path::Path::new(&format!("/n/{name}.org"))).unwrap()
}

fn at(name: &str, caret: usize) -> Screen {
    Screen::Note(Visit {
        path: note_path(name),
        caret,
    })
}

fn names(trail: &Trail) -> (Vec<String>, Vec<String>) {
    let name = |s: &&Screen| match s {
        Screen::Note(v) => v.path.file_stem(),
        Screen::Dashboard => "dashboard".to_owned(),
        Screen::Notebook(l) => l.tab.root().unwrap().display().to_string(),
    };
    let (back, ahead) = trail.stacks();
    (
        back.iter().map(name).collect(),
        ahead.iter().map(name).collect(),
    )
}

/// a, b, c, d followed in turn, then Back twice: b shows, a is behind, and c then d are ahead.
fn walked() -> Trail {
    let mut t = Trail::new(at("a", 0));
    t.followed(at("a", 1), at("b", 0));
    t.followed(at("b", 2), at("c", 0));
    t.followed(at("c", 3), at("d", 0));
    t.stepped(Step::Back, at("d", 4));
    t.stepped(Step::Back, at("c", 5));
    t
}

#[test]
fn a_step_back_keeps_the_caret_left_and_a_new_follow_drops_what_was_ahead() {
    let mut t = walked();
    assert_eq!(names(&t), (vec!["a".into()], vec!["d".into(), "c".into()]));
    assert_eq!(
        t.next(Step::Forward),
        Some(&at("c", 5)),
        "with the caret it was left at"
    );
    assert_eq!(t.next(Step::Back), Some(&at("a", 1)));
    t.followed(at("b", 6), at("e", 0));
    assert_eq!(names(&t), (vec!["a".into(), "b".into()], vec![]));
    assert!(!t.can(Step::Forward));
}

#[test]
fn a_gone_screen_is_dropped_one_step_either_way_and_the_rest_stay() {
    let mut t = walked();
    t.forget(Step::Forward);
    assert_eq!(names(&t), (vec!["a".into()], vec!["d".into()]));
    t.forget(Step::Back);
    assert_eq!(names(&t), (vec![], vec!["d".into()]));
    assert!(!t.can(Step::Back));
    t.forget(Step::Back);
    assert_eq!(
        names(&t),
        (vec![], vec!["d".into()]),
        "nothing behind to drop"
    );
}

#[test]
fn moved_rewrites_history_paths_and_forget_under_drops_trashed_entries() {
    let mut t = walked();
    let from = note_path("a");
    let to = note_path("renamed");
    t.moved(from.as_path(), to.as_path());
    assert_eq!(
        names(&t),
        (vec!["renamed".into()], vec!["d".into(), "c".into()])
    );
    t.forget_under(note_path("c").as_path());
    assert_eq!(names(&t), (vec!["renamed".into()], vec!["d".into()]));
}
