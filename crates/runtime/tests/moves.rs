use notebook::Index;
use runtime::{Move, check_move};
use std::fs;

#[test]
fn a_move_into_a_folder_is_answered_from_the_index_alone() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    fs::create_dir_all(work.join("f/f")).unwrap();
    for rel in ["a.org", "m.org", "f/m.org"] {
        fs::write(work.join(rel), "").unwrap();
    }
    let index = Index::scan(&work);
    fs::write(work.join("f/a.org"), "").unwrap();
    let at = |rel: &str| {
        let parts = rel.split('/').filter(|c| !c.is_empty());
        parts.fold(work.clone(), |p, c| p.join(c))
    };
    let clash = |rel: &str, can_replace| Move::Clash {
        target: at(rel),
        can_replace,
    };
    for (case, from, into, answer) in [
        ("where it is", "a.org", "", Move::NoOp),
        ("into itself", "f", "f", Move::Impossible),
        ("under itself", "f", "f/f", Move::Impossible),
        ("a name taken", "f/m.org", "", clash("m.org", true)),
        (
            "over the folder that holds it",
            "f/f",
            "",
            clash("f", false),
        ),
        (
            "a name only the disk knows",
            "a.org",
            "f",
            Move::Ok(at("f/a.org")),
        ),
    ] {
        assert_eq!(check_move(&at(from), &at(into), &index), answer, "{case}");
    }
}
