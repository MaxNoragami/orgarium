use notebook::{Index, LinkTarget, Place, Scope, file_tags, locate, notes_in, parse_link};
use std::path::Path;

#[test]
fn a_note_has_the_tags_of_all_its_filetags_lines_once_each_and_a_heading_none() {
    let text = "#+FILETAGS: :work:plans:\n* H\n:PROPERTIES:\n:ID: h\n:END:\n#+filetags: plans q1\n";
    let doc = org_syntax::parse(text);
    assert_eq!(file_tags(&doc), ["work", "plans", "q1"]);
    let notes = notes_in(&doc, Path::new("n.org"));
    assert_eq!(notes[0].tags, ["work", "plans", "q1"]);
    assert!(notes[1].heading && notes[1].tags.is_empty());
    assert!(file_tags(&org_syntax::parse("#+title: T\n* H :tag:\n")).is_empty());
}

#[test]
fn indexes_titles_ids_and_resolves_links() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("notes");
    let sub = dir.join("zettel");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    let a = sub.join("a.org");
    let b = dir.join("b.org");
    std::fs::write(
        &a,
        ":PROPERTIES:\n:ID: AAA\n:END:\n#+title: Alpha\n* Part\n:PROPERTIES:\n:ID: PPP\n:END:\n",
    )
    .unwrap();
    std::fs::write(&b, "* Beta heading\n").unwrap();
    let index = Index::scan(Scope::for_note(&a, &[]).root());
    let titles: Vec<_> = index
        .notes()
        .iter()
        .map(|n| (n.title.as_str(), n.id.as_deref()))
        .collect();
    assert_eq!(
        titles,
        [("b", None), ("Alpha", Some("AAA")), ("Part", Some("PPP"))]
    );
    let on_disk = |p: &Path| std::fs::metadata(p).unwrap().modified().ok();
    let times: Vec<_> = index.notes().iter().map(|n| n.modified).collect();
    assert_eq!(times, [on_disk(&b), on_disk(&a), on_disk(&a)]);
    assert_eq!(parse_link("id:PPP", &b), Some(LinkTarget::Id("PPP".into())));
    assert_eq!(index.lookup_id("PPP"), Some(a.as_path()));
    let doc = org_syntax::parse(&std::fs::read_to_string(&a).unwrap());
    assert_eq!(locate(&doc, "ppp"), Some(Place::Heading(2)));
    assert_eq!(locate(&doc, "AAA"), Some(Place::Note));
    assert_eq!(locate(&doc, "BBB"), None);
    let file = LinkTarget::File {
        path: b.clone(),
        relative: true,
    };
    assert_eq!(parse_link("file:../b.org", &a), Some(file));
    let home = parse_link("file:~/z.org", &a);
    assert!(
        matches!(
            home,
            Some(LinkTarget::File {
                relative: false,
                ..
            })
        ),
        "from home"
    );
    assert_eq!(Index::target(&index.notes()[0], &a), "file:../b.org");
    assert_eq!(
        parse_link("https://x.org", &a),
        Some(LinkTarget::External("https://x.org".into()))
    );
    for (target, from, title) in [
        ("id:aaa", &a, Some("Alpha")),
        ("id:AAA", &a, Some("Alpha")),
        ("id:ppp", &b, Some("Part")),
        ("file:a.org", &a, Some("Alpha")),
        ("file:../b.org", &a, Some("b")),
        ("id:none", &a, None),
        ("https://x.org", &a, None),
    ] {
        assert_eq!(index.title_of(target, from).as_deref(), title, "{target}");
    }
    for (path, held) in [
        (a.clone(), true),
        (b.clone(), true),
        (sub.clone(), true),
        (dir.join("c.org"), false),
        (sub.join("a"), false),
        (dir.join(".git"), false),
    ] {
        assert_eq!(index.has(&path), held, "{}", path.display());
    }
}
