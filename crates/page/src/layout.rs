//! The page laid out from the note's text: each block's shown text shaped into rows, blank lines as rows of their own, and the geometry that caret, clicks, Up/Down and selection share.
pub use super::block::Block;
use super::block::{Pass, Place, glyph, shape};
use super::breaker::Caches;
use crate::style;
use gpui::{Pixels, Window, px};
use org_model::BlockKind;
use org_text::{Deco, DecoKind, Indent, Note, Reveal};

/// Indent per level of quote nesting.
pub const QUOTE_INDENT: f32 = 22.;

pub const PAD_TOP: f32 = 40.;

/// The vertical extent of a quote, for its bar.
pub struct QuoteSpan {
    pub top: Pixels,
    pub bottom: Pixels,
    /// Left edge, relative to the text column.
    pub x: Pixels,
}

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
    ids: Vec<u64>,
    today: chrono::NaiveDate,
    rows: Vec<(Pixels, Pixels, Row)>,
    caches: Caches,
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

/// Where a block's text starts, from the indent among its block decorations: under the innermost item that holds it, or by its own indentation outside any list.
fn indent_x(decos: &[Deco]) -> Option<Pixels> {
    let indent = decos.iter().find_map(|d| match d.kind {
        DecoKind::Indent(n) => Some(n),
        _ => None,
    })?;
    match indent {
        Indent {
            items: 0,
            columns: 0,
        } => None,
        Indent { items: 0, columns } => Some(px(columns as f32 * 9.)),
        Indent { items, .. } => Some(px(ITEM_INDENT * items as f32)),
    }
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
        self.caches.next_round();
        let caches = std::mem::take(&mut self.caches);
        let pass = Pass {
            width,
            today,
            caches: &caches,
        };
        let mut candidates = super::reuse::candidates(
            std::mem::take(&mut self.blocks),
            (if same_style { &self.ids } else { &[] }, note.ids()),
            same_style && same_source,
            |b| b.give_back(&caches),
        );
        self.gaps.clear();
        self.quotes.clear();
        let text = note.text();
        let mut y = px(PAD_TOP);
        let mut prev_end = 0;
        let mut open: Vec<Pixels> = Vec::new();
        let paragraph = style::block_style(&BlockKind::Paragraph(Default::default()));
        let gap = paragraph.line_height;
        let body = glyph(&paragraph, gap, window);
        for (i, block, source) in note.blocks() {
            y = self.push_gaps(blank_lines(text, prev_end, source.start), y, gap, body);
            if let BlockKind::End(_) = block.kind
                && let Some(top) = open.pop()
            {
                self.quotes.push(QuoteSpan {
                    top,
                    bottom: y,
                    x: px(QUOTE_INDENT * open.len() as f32),
                });
            }
            let place = Place {
                depth: open.len(),
                indent: indent_x(&note.block_decorations(i)),
            };
            let old = candidates.next().flatten();
            let mut b = Block::reused(old, &source, place, (&self.revealed, reveal), &caches)
                .unwrap_or_else(|| shape(note, i, reveal, place, &pass, window));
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
        let y = self.push_gaps(
            blank_lines(text, prev_end, text.len()).chain(eof),
            y,
            gap,
            body,
        );
        self.height = y + px(160.);
        self.width = width;
        self.today = today;
        self.revision = note.revision();
        self.ids.clear();
        self.ids.extend_from_slice(note.ids());
        self.revealed.clone_from(reveal);
        self.rows = self.build_rows();
        drop(candidates);
        self.caches = caches;
    }

    /// A gap row of `height` for each blank line at `lines`, from `y` down; returns the bottom.
    fn push_gaps(
        &mut self,
        lines: impl Iterator<Item = usize>,
        mut y: Pixels,
        height: Pixels,
        glyph: (Pixels, Pixels),
    ) -> Pixels {
        for source in lines {
            self.gaps.push(Gap {
                source,
                top: y,
                height,
                glyph,
            });
            y += height;
        }
        y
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
