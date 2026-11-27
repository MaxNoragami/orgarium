//! Compare a written note with the original, block by block.
use org_model::{Block, BlockKind, Document, PlanningKind};

/// A block as canonical Org, without trailing blank lines. CLOSED stamps
/// are dropped: they record when a task was closed, which a replay can't
/// reproduce.
pub fn summary(b: &Block) -> Option<String> {
    let mut b = b.clone();
    b.forget_source();
    b.trailing.clear();
    // Continuation-line indentation is layout, not content.
    if let BlockKind::ListItem(item) = &mut b.kind {
        item.hang = format!("{}{}", item.indent, " ".repeat(item.marker.chars().count()));
    }
    if let BlockKind::Planning(p) = &mut b.kind {
        p.items.retain(|it| it.kind != PlanningKind::Closed);
        if p.items.is_empty() {
            return None;
        }
    }
    if is_blank(&b) {
        return None;
    }
    let doc = Document {
        blocks: vec![b],
        final_newline: true,
        ..Document::default()
    };
    Some(org_syntax::write(&doc).trim_end().to_owned())
}

/// Empty paragraphs are blank lines: spacing, not content.
fn is_blank(b: &Block) -> bool {
    matches!(&b.kind, BlockKind::Paragraph(p) if p.text.text.trim().is_empty())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergence {
    /// Index in the original's block summaries.
    pub at: usize,
    /// Block kind on the original's side, e.g. `Table`.
    pub kind: Option<String>,
    pub expected: Option<String>,
    pub got: Option<String>,
}

/// Kind name of a block, e.g. `Heading` or `Table`.
pub fn kind(b: &Block) -> String {
    format!("{:?}", b.kind)
        .split('(')
        .next()
        .unwrap_or("")
        .to_owned()
}

fn summaries(doc: &Document) -> (Vec<String>, Vec<String>) {
    doc.blocks
        .iter()
        .filter_map(|b| Some((summary(b)?, kind(b))))
        .unzip()
}

/// Where `got` differs from `expected`. Re-synchronises after a mismatch
/// so one problem is reported once.
pub fn diff(expected: &Document, got: &Document) -> Vec<Divergence> {
    let ((a, kinds), (b, _)) = (summaries(expected), summaries(got));
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            i += 1;
            j += 1;
            continue;
        }
        // Look a few blocks ahead for the next match on either side.
        let ahead = (1..60).find_map(|k| {
            if i + k < a.len() && j < b.len() && a[i + k] == b[j] {
                Some((k, 0))
            } else if j + k < b.len() && i < a.len() && a[i] == b[j + k] {
                Some((0, k))
            } else {
                None
            }
        });
        match ahead {
            Some((skip_a, skip_b)) => {
                for k in 0..skip_a.max(skip_b) {
                    out.push(Divergence {
                        at: i + k.min(skip_a),
                        kind: (k < skip_a).then(|| kinds[i + k].clone()),
                        expected: (k < skip_a).then(|| a[i + k].clone()),
                        got: (k < skip_b).then(|| b[j + k].clone()),
                    });
                }
                i += skip_a;
                j += skip_b;
            }
            None => {
                out.push(Divergence {
                    at: i,
                    kind: kinds.get(i).cloned(),
                    expected: a.get(i).cloned(),
                    got: b.get(j).cloned(),
                });
                i += 1;
                j += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_and_closed_stamps_are_not_differences() {
        let a = org_syntax::parse("* DONE A\nCLOSED: [2025-01-01 Wed 10:00]\n\nText\n\n\n- x\n");
        let b = org_syntax::parse("* DONE A\nText\n- x\n");
        assert_eq!(diff(&a, &b), []);
    }

    #[test]
    fn reports_each_problem_once() {
        let a = org_syntax::parse("* A\n\n| x |\n\nTail\n");
        let b = org_syntax::parse("* A\n\nTail\n");
        let d = diff(&a, &b);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].expected.as_deref(), Some("| x |"));
        assert_eq!(d[0].got, None);
    }
}
