//! Org elements typed a line at a time: a table row by row, a property
//! drawer from `:PROPERTIES:` to `:END:`, a LaTeX environment, a dynamic
//! block. Each line is its own paragraph while typed (kept apart by a
//! blank line); once the lines read as one element, they become it.
use crate::{Editor, Pos, Selection};
use org_model::{Block, BlockKind, Document};

/// Lines that start an element spanning several lines.
fn opens(text: &str) -> bool {
    let t = text.trim_start();
    let lower = t.to_ascii_lowercase();
    t.starts_with('|')
        || t.starts_with(": ")
        || t.trim_end() == ":"
        || t.starts_with("\\begin{")
        || lower.starts_with("#+begin:")
        || (t.starts_with(':') && t.trim_end().ends_with(':') && t.len() > 2)
}

impl Editor {
    /// The line text of block `i`, if it is a line typed as text: a
    /// paragraph or list item, or a table or drawer it already joined.
    fn run_part(&self, i: usize) -> bool {
        matches!(
            self.doc.blocks.get(i).map(|b| &b.kind),
            Some(
                BlockKind::Paragraph(_)
                    | BlockKind::ListItem(_)
                    | BlockKind::Keyword(_)
                    | BlockKind::Literal(_)
                    | BlockKind::Table(_)
                    | BlockKind::Drawer(_)
            )
        )
    }

    /// Read the lines from an opening line down to block `i` as Org; if
    /// they are one element now, they become it. Returns its index.
    pub(crate) fn settle_run(&mut self, i: usize) -> Option<usize> {
        // Back to the nearest opener, through lines with no blank between.
        let mut start = None;
        let mut j = i;
        loop {
            // Typed lines are kept apart by a blank line each, so they stay
            // paragraphs; more than that ends the run.
            if !self.run_part(j) || (j < i && self.doc.blocks[j].trailing.matches('\n').count() > 1)
            {
                break;
            }
            // As Org: `\begin{align}` typed is a math atom in the text.
            let first_line = org_of(&self.doc.blocks[j]);
            if opens(&first_line) {
                start = Some(j);
            }
            if j == 0 || i - j > 400 {
                break;
            }
            j -= 1;
        }
        let start = start?;
        if start == i && !matches!(self.doc.blocks[i].kind, BlockKind::Paragraph(_)) {
            return None;
        }
        // A drawer reads as one only under its heading (and planning).
        let mut context = Vec::new();
        let mut k = start;
        while k > 0
            && matches!(
                self.doc.blocks[k - 1].kind,
                BlockKind::Heading(_) | BlockKind::Planning(_)
            )
            && self.doc.blocks[k - 1].trailing.is_empty()
        {
            k -= 1;
            context.insert(0, self.doc.blocks[k].clone());
            if matches!(self.doc.blocks[k].kind, BlockKind::Heading(_)) {
                break;
            }
        }
        let n = context.len();
        let mut blocks = context;
        for b in &self.doc.blocks[start..=i] {
            let mut b = b.clone();
            b.trailing.clear();
            b.forget_source();
            blocks.push(b);
        }
        let text = org_syntax::write(&Document {
            blocks,
            final_newline: true,
            ..Document::default()
        });
        let mut parsed = org_syntax::parse(&text);
        parsed.forget_sources();
        if parsed.blocks.len() != n + 1 {
            return None;
        }
        let read = parsed.blocks.pop()?;
        if matches!(read.kind, BlockKind::Paragraph(_) | BlockKind::ListItem(_)) {
            return None;
        }
        let trailing = std::mem::take(&mut self.doc.blocks[i].trailing);
        self.doc
            .blocks
            .splice(start..=i, [Block { trailing, ..read }]);
        self.sel = Selection::caret(Pos::new(start, 0));
        if self.raw.is_some_and(|r| r >= start) {
            self.raw = None;
        }
        Some(start)
    }
}

fn org_of(b: &Block) -> String {
    let mut b = b.clone();
    b.trailing.clear();
    org_syntax::write(&Document {
        blocks: vec![b],
        ..Document::default()
    })
}
