//! The page laid out from the note's text: each block's shown text shaped into rows, blank lines as rows of their own, and the geometry that caret, clicks, Up/Down and selection share. After an edit only the blocks it changed are laid out again; those below move.
pub use super::block::Block;
use super::block::{Pass, Place, glyph, shape};
use super::breaker::Caches;
use crate::style;
use gpui::{Pixels, Window, px};
use org_model::BlockKind;
use org_text::{Deco, DecoKind, Indent, Note, Reveal};
use std::ops::Range;

/// Indent per level of quote nesting.
pub const QUOTE_INDENT: f32 = 22.;

pub const PAD_TOP: f32 = 40.;

/// The vertical extent of a quote, for its bar.
pub struct QuoteSpan {
    pub top: Pixels,
    pub bottom: Pixels,
    /// Left edge, relative to the text column.
    pub x: Pixels,
    /// The blocks that open and close it.
    pub(crate) begin: usize,
    pub(crate) end: usize,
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
    /// The length of the text and its leading blank lines, as laid out.
    len: usize,
    leading: String,
    today: chrono::NaiveDate,
    pub(crate) rows: Vec<(Pixels, Pixels, Row)>,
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

/// The blocks to lay out again: `start..old` of the old layout become `start..new` of the note.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Span {
    pub start: usize,
    pub old: usize,
    pub new: usize,
}

/// How far a list item's text sits right of its parent's.
const ITEM_INDENT: f32 = 26.;

/// Where a block's text starts, from the indent among its block decorations: under the innermost item that holds it, or by its own indentation outside any list.
pub(crate) fn indent_x(decos: &[Deco]) -> Option<Pixels> {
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
pub(crate) fn blank_lines(text: &str, from: usize, to: usize) -> impl Iterator<Item = usize> + '_ {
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
        let count = note.doc().blocks.len();
        let span = if same_style {
            self.span(note, reveal)
        } else {
            self.ids = vec![0; self.blocks.len()];
            Span {
                start: 0,
                old: self.blocks.len(),
                new: count,
            }
        };
        self.relay(note, reveal, &span, &pass, window);
        self.ids.splice(
            span.start..span.old,
            note.ids()[span.start..span.new].iter().copied(),
        );
        self.width = width;
        self.today = today;
        self.revision = note.revision();
        self.len = note.len();
        self.leading.clone_from(&note.doc().leading);
        self.revealed.clone_from(reveal);
        self.caches = caches;
    }

    /// The blocks an edit or a change of what is revealed reaches: from the first that is no longer the same, with the same lines, to the last; the blocks after it moved by the edit alone.
    fn span(&self, note: &Note, reveal: &Reveal) -> Span {
        let (old_n, new_n) = (self.blocks.len(), note.doc().blocks.len());
        let ids = note.ids();
        let lines = |i: usize| note.block(i).map(|(_, r)| r).unwrap_or_default();
        let moved = |r: &Range<usize>, by: isize| {
            r.start.wrapping_add_signed(by)..r.end.wrapping_add_signed(by)
        };
        let same = |old: usize, new: usize, by: isize| {
            self.ids[old] == ids[new] && moved(&self.blocks[old].source, by) == lines(new)
        };
        let mut start = 0;
        if note.doc().leading == self.leading {
            while start < old_n.min(new_n) && same(start, start, 0) {
                start += 1;
            }
        }
        let by = note.len() as isize - self.len as isize;
        let mut kept = 0;
        while kept < (old_n - start).min(new_n - start)
            && same(old_n - 1 - kept, new_n - 1 - kept, by)
        {
            kept += 1;
        }
        let mut end = new_n - kept;
        let first = start;
        let old_at = |at: usize| {
            let k = self.blocks.partition_point(|b| b.source.start <= at);
            let k = k.checked_sub(1)?;
            (k < first)
                .then_some(k)
                .or_else(|| (k >= old_n - kept).then(|| k + new_n - old_n))
        };
        let olds = self.revealed.iter().filter_map(|&(a, _)| old_at(a));
        let news = reveal.iter().filter_map(|&(a, _)| note.block_at(a));
        let reached: Vec<usize> = olds.chain(news).collect();
        for k in reached {
            start = start.min(k);
            end = end.max(k + 1);
        }
        let end = end.min(new_n).max(start);
        Span {
            start,
            old: end + old_n - new_n,
            new: end,
        }
    }

    /// Lay out `span` of the note again and move what follows it.
    fn relay(&mut self, note: &Note, reveal: &Reveal, span: &Span, pass: &Pass, window: &Window) {
        let text = note.text();
        let (y0, from) = match span.start.checked_sub(1).map(|k| &self.blocks[k]) {
            None => (px(PAD_TOP), 0),
            Some(b) => (super::relay::below(b), (b.source.end + 1).min(text.len())),
        };
        let open: Vec<(Pixels, usize)> = (self.quotes.iter())
            .filter(|q| q.begin < span.start && q.end >= span.start)
            .map(|q| (q.top, q.begin))
            .collect();
        let mut part = super::relay::Part::new(span.start, y0, from, open);
        let olds: Vec<Block> = self.blocks.drain(span.start..span.old).collect();
        let mut candidates = super::reuse::candidates(
            olds,
            (
                &self.ids[span.start..span.old],
                &note.ids()[span.start..span.new],
            ),
            false,
            |b| b.give_back(pass.caches),
        );
        let was = std::mem::take(&mut self.revealed);
        for i in span.start..span.new {
            let old = candidates.next().flatten();
            part.block(note, i, old, (&was, reveal), pass, window);
        }
        drop(candidates);
        let next = (span.new < note.doc().blocks.len()).then_some(span.new);
        let next_start = next.map_or(text.len(), |i| {
            note.block(i).map_or(text.len(), |(_, r)| r.start)
        });
        let eof =
            (next.is_none() && (text.is_empty() || text.ends_with('\n'))).then_some(text.len());
        part.gaps_until(text, next_start, eof, window);
        self.place(part, span, note, next);
    }

    /// Put the blocks laid out again in place, and move the blocks, blank lines, rows and quote bars after them.
    fn place(
        &mut self,
        mut part: super::relay::Part,
        span: &Span,
        note: &Note,
        next: Option<usize>,
    ) {
        let by_text = note.len() as isize - self.len as isize;
        let by_blocks = span.new as isize - span.old as isize;
        let gap0 = self.gaps.partition_point(|g| g.source < part.from);
        let row0 = self.rows.partition_point(|r| r.0 < part.top);
        let (gap1, row1, dy) = match next {
            Some(_) => {
                let b = &self.blocks[span.start];
                let new_top = super::relay::down(part.y, b.style.above);
                (
                    self.gaps.partition_point(|g| g.source < b.source.start),
                    self.rows.partition_point(|r| r.0 < b.top),
                    new_top - b.top,
                )
            }
            None => (self.gaps.len(), self.rows.len(), px(0.)),
        };
        let by_gaps = part.gaps.len() as isize - (gap1 - gap0) as isize;
        for b in &mut self.blocks[span.start..] {
            b.top += dy;
            b.source = b.source.start.wrapping_add_signed(by_text)
                ..b.source.end.wrapping_add_signed(by_text);
        }
        for g in &mut self.gaps[gap1..] {
            g.top += dy;
            g.source = g.source.wrapping_add_signed(by_text);
        }
        self.height = match next {
            Some(_) => self.height + dy,
            None => part.y + px(160.),
        };
        let rows = part.rows(gap0);
        self.quotes = part.quotes(std::mem::take(&mut self.quotes), span, dy);
        self.blocks.splice(span.start..span.start, part.blocks);
        self.gaps.splice(gap0..gap1, part.gaps);
        for r in &mut self.rows[row1..] {
            r.0 = match &mut r.2 {
                Row::Text { block, line, row } => {
                    *block = block.wrapping_add_signed(by_blocks);
                    super::relay::row_top(&self.blocks[*block], *line, *row)
                }
                Row::Gap(k) => {
                    *k = k.wrapping_add_signed(by_gaps);
                    self.gaps[*k].top
                }
            };
        }
        self.rows.splice(row0..row1, rows);
    }

    /// Rows top to bottom.
    pub fn rows(&self) -> &[(Pixels, Pixels, Row)] {
        &self.rows
    }
}

/// The body line box: blank lines are rows of this height, with the caret where body text puts it.
pub(crate) fn body_line(window: &Window) -> (Pixels, (Pixels, Pixels)) {
    let paragraph = style::block_style(&BlockKind::Paragraph(Default::default()));
    let gap = paragraph.line_height;
    (gap, glyph(&paragraph, gap, window))
}

/// Shape block `i`, or keep `old` where it shows the same.
pub(crate) fn block_at(
    note: &Note,
    i: usize,
    old: Option<Block>,
    place: Place,
    reveals: (&Reveal, &Reveal),
    pass: &Pass,
    window: &Window,
) -> Block {
    let (_, source) = note.block(i).expect("a block");
    Block::reused(old, &source, place, reveals, pass.caches)
        .unwrap_or_else(|| shape(note, i, reveals.1, place, pass, window))
}
