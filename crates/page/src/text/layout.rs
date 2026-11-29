//! The page laid out from the note's text: each block's shown text
//! shaped into rows, blank lines as rows of their own, and the geometry
//! that caret, clicks, Up/Down and selection share.
pub use super::block::Block;
use super::block::{Place, glyph, shape};
use crate::layout::{PAD_TOP, QUOTE_INDENT, QuoteSpan};
use crate::style;
use gpui::{Pixels, Window, px};
use org_model::{BlockKind, Document};
use org_text::{Note, Reveal};
use std::sync::Arc;

/// A blank line: a row where the caret can be, at `source`.
pub struct Gap {
    pub source: usize,
    pub top: Pixels,
    pub height: Pixels,
    pub glyph: (Pixels, Pixels),
}

#[derive(Default)]
pub struct TextLayout {
    pub blocks: Vec<Block>,
    pub gaps: Vec<Gap>,
    pub quotes: Vec<QuoteSpan>,
    pub height: Pixels,
    pub width: Pixels,
    pub revealed: Reveal,
    revision: u64,
    doc: Arc<Document>,
    today: chrono::NaiveDate,
    rows: Vec<(Pixels, Pixels, Row)>,
}

/// A row as drawn: in a block's line, or a blank line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    Text {
        block: usize,
        line: usize,
        row: usize,
    },
    Gap(usize),
}

/// How far a list item's text sits right of its parent's.
const ITEM_INDENT: f32 = 26.;

/// The list items open above a block: each one's indent in columns and
/// the x its text starts at.
#[derive(Default)]
struct Items(Vec<(usize, Pixels)>);

impl Items {
    /// Where a block on `lines` starts its text: an item right of
    /// its parent item's text, another indented block under the item it
    /// belongs to; `None` for a block that belongs to no item.
    fn place(&mut self, kind: &BlockKind, lines: &str) -> Option<Pixels> {
        let item = matches!(kind, BlockKind::ListItem(_));
        let cols = style::columns(indentation(lines));
        while self.0.last().is_some_and(|&(c, _)| c >= cols) {
            self.0.pop();
        }
        let parent = self.0.last().map(|&(_, x)| x);
        if item {
            let x = parent.unwrap_or(px(0.)) + px(ITEM_INDENT);
            self.0.push((cols, x));
            Some(x)
        } else if cols > 0 {
            Some(parent.unwrap_or(px(cols as f32 * 9.)))
        } else {
            None
        }
    }
}

/// The spaces and tabs a line starts with.
fn indentation(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// Blank lines from `from` up to `to` (exclusive), each an offset.
fn blank_lines(text: &str, from: usize, to: usize) -> impl Iterator<Item = usize> + '_ {
    text[from..to].split_inclusive('\n').scan(from, |at, s| {
        let start = *at;
        *at += s.len();
        Some(start)
    })
}

impl TextLayout {
    pub fn matches_source(&self, note: &Note) -> bool {
        self.revision == note.revision()
    }

    pub fn update(&mut self, note: &Note, reveal: &Reveal, width: Pixels, window: &Window) {
        let today = chrono::Local::now().date_naive();
        let same_style = self.width == width && self.today == today;
        let same_source = self.matches_source(note);
        if same_style && same_source && self.revealed == *reveal {
            return;
        }
        let mut candidates = super::reuse::candidates(
            std::mem::take(&mut self.blocks),
            if same_style { &self.doc.blocks } else { &[] },
            &note.doc().blocks,
            same_style && same_source,
        );
        self.gaps.clear();
        self.quotes.clear();
        let text = note.text();
        let mut y = px(PAD_TOP);
        let mut prev_end = 0;
        let mut open: Vec<Pixels> = Vec::new();
        let mut items = Items::default();
        let paragraph = style::block_style(&BlockKind::Paragraph(Default::default()));
        let gap = paragraph.line_height;
        let body = glyph(&paragraph, gap, window);
        for (i, block, source) in note.blocks() {
            for at in blank_lines(text, prev_end, source.start) {
                self.gaps.push(Gap {
                    source: at,
                    top: y,
                    height: gap,
                    glyph: body,
                });
                y += gap;
            }
            if let BlockKind::End(_) = block.kind
                && let Some(top) = open.pop()
            {
                self.quotes.push(QuoteSpan {
                    top,
                    bottom: y,
                    x: px(QUOTE_INDENT * open.len() as f32),
                    callout: false,
                });
            }
            let place = Place {
                depth: open.len(),
                indent: items.place(&block.kind, &text[source.clone()]),
            };
            let mut b = candidates
                .next()
                .flatten()
                .and_then(|b| b.reuse(&source, place, &self.revealed, reveal))
                .unwrap_or_else(|| shape(note, i, reveal, place, width, today, window));
            y += b.style.above;
            b.top = y;
            y += b.height;
            if let BlockKind::Begin(_) = block.kind {
                open.push(y);
            }
            if b.boxed {
                y += px(12.);
            }
            prev_end = (source.end + 1).min(text.len());
            self.blocks.push(b);
        }
        // A blank row for each trailing line and one to write on at EOF.
        let eof = (text.is_empty() || text.ends_with('\n')).then_some(text.len());
        for at in blank_lines(text, prev_end, text.len()).chain(eof) {
            self.gaps.push(Gap {
                source: at,
                top: y,
                height: gap,
                glyph: body,
            });
            y += gap;
        }
        self.height = y + px(160.);
        self.width = width;
        self.today = today;
        self.revision = note.revision();
        self.doc = note.doc_snapshot();
        self.revealed.clone_from(reveal);
        self.rows = self.build_rows();
    }

    /// Rows top to bottom.
    pub fn rows(&self) -> &[(Pixels, Pixels, Row)] {
        &self.rows
    }

    fn build_rows(&self) -> Vec<(Pixels, Pixels, Row)> {
        let mut rows: Vec<(Pixels, Pixels, Row)> = Vec::new();
        for (k, b) in self.blocks.iter().enumerate() {
            for (n, line) in b.lines.iter().enumerate() {
                let h = b.style.line_height;
                for r in 0..line.rows.len() {
                    let top = b.top + line.top + h * r as f32;
                    let row = Row::Text {
                        block: k,
                        line: n,
                        row: r,
                    };
                    rows.push((top, h, row));
                }
            }
        }
        for (k, g) in self.gaps.iter().enumerate() {
            rows.push((g.top, g.height, Row::Gap(k)));
        }
        rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        rows
    }
}
