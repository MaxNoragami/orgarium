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

type Put = fn(&std::path::Path) -> std::io::Result<std::path::PathBuf>;

#[test]
fn a_move_or_copy_lands_at_the_name_asked_or_the_first_free_one_never_over_one_taken() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path().to_path_buf();
    for rel in ["a.org", "x.org", "y.org", "b/a.org", "b/x.org"] {
        fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
        fs::write(d.join(rel), rel).unwrap();
    }
    let rows: [(&str, Put, Result<&str, std::io::ErrorKind>); 4] = [
        (
            "a copy as a free name",
            |d| Ok(runtime::copy_as(&d.join("a.org"), &d.join("b/c.org"), None)?.to),
            Ok("b/c.org"),
        ),
        (
            "a copy as a name taken",
            |d| Ok(runtime::copy_as(&d.join("a.org"), &d.join("b/a.org"), None)?.to),
            Err(std::io::ErrorKind::AlreadyExists),
        ),
        (
            "a move to the first free name",
            |d| runtime::move_free(&d.join("x.org"), &d.join("b")),
            Ok("b/x 2.org"),
        ),
        (
            "a move as a name taken",
            |d| {
                runtime::rename_no_overwrite(&d.join("y.org"), &d.join("b/a.org"))
                    .map(|()| d.join("b/a.org"))
            },
            Err(std::io::ErrorKind::AlreadyExists),
        ),
    ];
    for (case, put, landed) in rows {
        let got = put(&d).map_err(|e| e.kind());
        assert_eq!(got, landed.map(|rel| d.join(rel)), "{case}");
    }
    assert_eq!(
        fs::read_to_string(d.join("b/a.org")).unwrap(),
        "b/a.org",
        "never over one taken"
    );
}
