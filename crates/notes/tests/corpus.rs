//! Resolve every ID link in the notes corpus (FOLIO_CORPUS, default ~/notes).
use folio_doc::{AtomKind, BlockKind, MarkKind};
use std::path::PathBuf;

#[test]
fn id_links_resolve() {
    let root = std::env::var_os("FOLIO_CORPUS")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join("notes")));
    let Some(root) = root.filter(|r| r.exists()) else {
        return;
    };
    let index = folio_notes::Index::scan(&root);
    let (mut total, mut missing) = (0, Vec::new());
    for note in index.notes.iter().filter(|n| n.block.is_none()) {
        let doc = folio_org::parse(&std::fs::read_to_string(&note.path).unwrap());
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
                    missing.push((
                        note.path.strip_prefix(&root).unwrap().display().to_string(),
                        target,
                    ));
                }
            }
        }
    }
    eprintln!(
        "{} notes, {total} id links, {} unresolved",
        index.notes.len(),
        missing.len()
    );
    for m in &missing {
        eprintln!("  {} -> {}", m.0, m.1);
    }
    assert!(
        total == 0 || missing.len() * 10 < total,
        "most ID links should resolve"
    );
}
