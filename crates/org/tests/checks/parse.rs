//! Checks of our own parser: it reads anything, writes back the same bytes, and reads its canonical form the same.
use org_model::{Block, BlockKind, Document, Rich, Row, Table};

/// Reading, lossless writing and canonical rewriting all use the same initial parse.
pub fn check_document(s: &str) -> Result<(), String> {
    let doc = org_syntax::parse(s);
    for b in &doc.blocks {
        org_syntax::spans::spans(b.source.as_deref().unwrap_or_default());
    }
    let written = org_syntax::write(&doc);
    if written != s {
        return Err(format!("round trip wrote {written:?}"));
    }
    canonical_reads_the_same(doc)
}

/// `s` written from its structure, as an edit writes it, reads back the same, and writing it again changes nothing.
///
/// Two differences are allowed, as Org makes them: a table is written aligned,
/// and a heading whose title starts with a word the file declares a TODO
/// keyword reads that word as its keyword once written again.
pub fn canonical_reads_the_same(mut canonical: Document) -> Result<(), String> {
    canonical.forget_sources();
    let rewritten = org_syntax::write(&canonical);
    let again = canonical_of(&rewritten);
    let exempt = difference(&canonical, &again)
        .map_err(|why| format!("canonical form {rewritten:?} reads differently: {why}"))?;
    let (before, after) = (written_blocks(&canonical), written_blocks(&again));
    let moved = (0..before.len()).find(|&n| !exempt.contains(&n) && before[n] != after[n]);
    if let Some(n) = moved {
        return Err(format!(
            "canonical form {rewritten:?} is not stable at block {n}"
        ));
    }
    Ok(())
}

/// Spans of `s` lie inside it, in order, on character boundaries, and every timestamp found does too.
pub fn inline_holds(s: &str) -> Result<(), String> {
    org_syntax::parse_inline(s);
    let mut end = 0;
    for span in org_syntax::spans::spans(s) {
        let r = &span.range;
        if r.start < end || r.end > s.len() || r.start >= r.end || s.get(r.clone()).is_none() {
            return Err(format!("span {r:?} after {end}"));
        }
        end = r.end;
    }
    for (at, _) in s.char_indices() {
        if let Some((_, len)) = org_syntax::parse_timestamp(&s[at..])
            && s.get(at..at + len).is_none()
        {
            return Err(format!("timestamp at {at} of length {len}"));
        }
    }
    Ok(())
}

/// Inline text with every atom written from its structure, entities too, reads the same.
pub fn inline_rewrites(s: &str) -> Result<(), String> {
    let bare = |s: &str| {
        let mut r = org_syntax::parse_inline(s);
        r.atoms.iter_mut().for_each(|a| a.source = None);
        r
    };
    let rich = bare(s);
    let written = org_syntax::write_inline(&rich);
    if bare(&written) != rich {
        return Err(format!("written as {written:?}, which reads differently"));
    }
    Ok(())
}

/// `doc` to be written from its structure, as after an edit.
pub fn canonical(doc: &Document) -> Document {
    let mut doc = doc.clone();
    doc.forget_sources();
    doc
}

fn canonical_of(s: &str) -> Document {
    canonical(&org_syntax::parse(s))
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
