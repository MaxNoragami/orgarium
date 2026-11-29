//! Resolve ID links across the folders in `NOTES_CORPUS`.
use org_model::{AtomKind, BlockKind, MarkKind};

#[test]
#[ignore = "real notes; make corpus"]
fn corpus_id_links_resolve() {
    let mut index = notebook::Index {
        notes: testkit::corpus_roots()
            .iter()
            .flat_map(|root| notebook::Index::scan(root).notes)
            .collect(),
        ..Default::default()
    };
    index
        .notes
        .sort_by(|a, b| (&a.path, a.heading, &a.id).cmp(&(&b.path, b.heading, &b.id)));
    index.notes.dedup();
    let (mut total, mut missing) = (0, 0);
    for note in index.notes.iter().filter(|n| !n.heading) {
        let doc = org_syntax::parse(&std::fs::read_to_string(&note.path).unwrap());
        for b in &doc.blocks {
            let rich = match &b.kind {
                BlockKind::Paragraph(p) => &p.text,
                BlockKind::ListItem(i) => &i.text,
                BlockKind::Heading(h) => &h.title,
                _ => continue,
            };
            let marks = rich.marks.iter().filter_map(|m| match &m.kind {
                MarkKind::Link(t) => Some(t.clone()),
                _ => None,
            });
            let atoms = rich.atoms.iter().filter_map(|a| match &a.kind {
                AtomKind::Link(t) => Some(t.clone()),
                _ => None,
            });
            for target in marks.chain(atoms).filter(|t| t.starts_with("id:")) {
                total += 1;
                if index.resolve(&target, &note.path).is_none() {
                    missing += 1;
                }
            }
        }
    }
    eprintln!(
        "{} notes, {total} id links, {missing} unresolved",
        index.notes.len()
    );
    assert!(
        total == 0 || missing * 10 < total,
        "most ID links should resolve"
    );
}
