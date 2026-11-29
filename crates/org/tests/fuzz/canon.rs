//! Documents written from their structure, as after an edit, and how two of them differ.
use org_model::{Block, BlockKind, Document, Rich, Row, Table};

/// `doc` to be written from its structure, as after an edit.
pub fn canonical(doc: &Document) -> Document {
    let mut doc = doc.clone();
    doc.forget_sources();
    doc
}

/// The blocks `b` reads differently on purpose, as `captured` allows, or how else it differs from `a`.
pub fn difference(a: &Document, b: &Document) -> Result<Vec<usize>, String> {
    if (&a.leading, a.final_newline, a.blocks.len())
        != (&b.leading, b.final_newline, b.blocks.len())
    {
        return Err("document shape".into());
    }
    let mut exempt = Vec::new();
    for (n, (x, y)) in a.blocks.iter().zip(&b.blocks).enumerate() {
        if same_block(x, y) {
            continue;
        }
        if captured(x, y) {
            exempt.push(n);
            continue;
        }
        return Err(format!("block {n}: {:?} became {:?}", x.kind, y.kind));
    }
    Ok(exempt)
}

/// Each block written on its own, as the document's bytes for it.
pub fn written_blocks(doc: &Document) -> Vec<String> {
    let one = |b: &Block| Document {
        blocks: vec![b.clone()],
        final_newline: true,
        ..Document::default()
    };
    doc.blocks
        .iter()
        .map(|b| org_syntax::write(&one(b)))
        .collect()
}

fn same_block(x: &Block, y: &Block) -> bool {
    if x.trailing != y.trailing {
        return false;
    }
    match (&x.kind, &y.kind) {
        (BlockKind::Table(s), BlockKind::Table(t)) => padded(s) == padded(t),
        (a, b) => a == b,
    }
}

/// A table as aligned: every row as wide as the widest, like `org-table-align`.
fn padded(t: &Table) -> Table {
    let width = t
        .rows
        .iter()
        .map(|r| match r {
            Row::Cells(c) => c.len(),
            Row::Rule => 0,
        })
        .max()
        .unwrap_or(0);
    let mut t = t.clone();
    for r in &mut t.rows {
        if let Row::Cells(c) = r {
            c.resize(width, Rich::default());
        }
    }
    t
}

/// Heading `x`, written again, starts with a keyword the file defines, as `<2026-11-30` from a date or `[#A]` from a priority, and `y` is that line read with only that keyword.
fn captured(x: &Block, y: &Block) -> bool {
    let (BlockKind::Heading(g), BlockKind::Heading(h)) = (&x.kind, &y.kind) else {
        return false;
    };
    let Some(k) = h
        .keyword
        .as_deref()
        .filter(|_| g.keyword.is_none() && x.trailing == y.trailing)
    else {
        return false;
    };
    let mut line = written_blocks(&Document {
        blocks: vec![x.clone()],
        ..Document::default()
    })
    .remove(0);
    line.truncate(line.trim_end_matches('\n').len());
    let Some(rest) = line[g.level..].trim_start().strip_prefix(k) else {
        return false;
    };
    if !(rest.is_empty() || rest.starts_with(' ')) {
        return false;
    }
    let read = org_syntax::parse(&format!("#+TODO: {k} |\n{line}\n"));
    let BlockKind::Heading(mut expected) = read.blocks[1].kind.clone() else {
        return false;
    };
    expected.title.forget_sources();
    *h == expected
}
