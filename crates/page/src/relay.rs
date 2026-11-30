//! The part of the page an edit lays out again: its blocks, the blank lines among them, and the quote bars they close, from the state the blocks above leave.
use super::block::{Pass, Place};
use super::layout::{
    Block, Gap, QUOTE_INDENT, QuoteSpan, Row, Span, blank_lines, block_at, body_line, indent_x,
};
use gpui::{Pixels, Window, px};
use org_model::BlockKind;
use org_text::{Note, Reveal};

/// `by` below `y`, on a grid of a sixteenth of a pixel, so that moving a place by the difference of two such places is exact and a page laid out again puts every row where a fresh page puts it.
pub fn down(y: Pixels, by: Pixels) -> Pixels {
    px(((f32::from(y) + f32::from(by)) * 16.).round() / 16.)
}

/// Where the page goes on below block `b`.
pub fn below(b: &Block) -> Pixels {
    let y = down(b.top, b.height);
    if b.boxed { down(y, px(12.)) } else { y }
}

/// Where row `row` of `line` of block `b` starts down the page.
pub fn row_top(b: &Block, line: usize, row: usize) -> Pixels {
    b.top + b.lines[line].top + b.style.line_height * row as f32
}

pub struct Part {
    /// The first block laid out again, where it starts down the page, and the offset after the block above it.
    pub start: usize,
    pub top: Pixels,
    pub from: usize,
    /// How far down the page the part reaches, and the offset it has read to.
    pub y: Pixels,
    read: usize,
    /// The quotes open here: where each one's body starts, and its first block.
    open: Vec<(Pixels, usize)>,
    pub blocks: Vec<Block>,
    pub gaps: Vec<Gap>,
    closed: Vec<QuoteSpan>,
    line: Option<(Pixels, (Pixels, Pixels))>,
}

impl Part {
    pub fn new(start: usize, top: Pixels, from: usize, open: Vec<(Pixels, usize)>) -> Self {
        Self {
            start,
            top,
            from,
            y: top,
            read: from,
            open,
            blocks: Vec::new(),
            gaps: Vec::new(),
            closed: Vec::new(),
            line: None,
        }
    }

    /// Lay out block `i` below the part, or keep `old` where it shows the same.
    pub fn block(
        &mut self,
        note: &Note,
        i: usize,
        old: Option<Block>,
        reveals: (&Reveal, &Reveal),
        pass: &Pass,
        window: &Window,
    ) {
        let (block, source) = note.block(i).expect("a block");
        self.gaps_until(note.text(), source.start, None, window);
        if let BlockKind::End(_) = block.kind
            && let Some((top, begin)) = self.open.pop()
        {
            self.closed.push(QuoteSpan {
                top,
                bottom: self.y,
                x: px(QUOTE_INDENT * self.open.len() as f32),
                begin,
                end: i,
            });
        }
        let place = Place {
            depth: self.open.len(),
            indent: indent_x(&note.block_decorations(i)),
        };
        let mut b = block_at(note, i, old, place, reveals, pass, window);
        self.y = down(self.y, b.style.above);
        b.top = self.y;
        self.y = down(self.y, b.height);
        if let BlockKind::Begin(_) = block.kind {
            self.open.push((self.y, i));
        }
        if b.boxed {
            self.y = down(self.y, px(12.));
        }
        self.read = (source.end + 1).min(note.text().len());
        self.blocks.push(b);
    }

    /// A gap row for each blank line from where the part has read up to `to`, and one at `eof`.
    pub fn gaps_until(&mut self, text: &str, to: usize, eof: Option<usize>, window: &Window) {
        let (height, glyph) = *self.line.get_or_insert_with(|| body_line(window));
        for source in blank_lines(text, self.read, to).chain(eof) {
            self.gaps.push(Gap {
                source,
                top: self.y,
                height,
                glyph,
            });
            self.y = down(self.y, height);
        }
    }

    /// The part's rows top to bottom, its first blank line being gap `gap0` of the page.
    pub fn rows(&self, gap0: usize) -> Vec<(Pixels, Pixels, Row)> {
        let mut rows: Vec<(Pixels, Pixels, Row)> = Vec::new();
        for (k, b) in self.blocks.iter().enumerate() {
            let h = b.style.line_height;
            for (n, line) in b.lines.iter().enumerate() {
                for r in 0..line.rows.len() {
                    let row = Row::Text {
                        block: self.start + k,
                        line: n,
                        row: r,
                    };
                    rows.push((row_top(b, n, r), h, row));
                }
            }
        }
        for (k, g) in self.gaps.iter().enumerate() {
            rows.push((g.top, g.height, Row::Gap(gap0 + k)));
        }
        rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        rows
    }

    /// The page's quote bars with the part in place of `span`: those above it as they were, those below moved `dy`, and those open across its end closed where they were.
    pub fn quotes(&mut self, old: Vec<QuoteSpan>, span: &Span, dy: Pixels) -> Vec<QuoteSpan> {
        let moved = |i: usize| i + span.new - span.old;
        let mut out = Vec::with_capacity(old.len());
        let mut across = Vec::new();
        for q in old {
            if q.end < span.start {
                out.push(q);
            } else if q.begin >= span.old {
                out.push(QuoteSpan {
                    top: q.top + dy,
                    bottom: q.bottom + dy,
                    begin: moved(q.begin),
                    end: moved(q.end),
                    ..q
                });
            } else if q.end >= span.old {
                across.push(q);
            }
        }
        across.sort_by_key(|q| q.begin);
        debug_assert_eq!(across.len(), self.open.len(), "quotes open across the part");
        out.append(&mut self.closed);
        for (&(top, begin), q) in self.open.iter().zip(across) {
            out.push(QuoteSpan {
                top,
                bottom: q.bottom + dy,
                x: q.x,
                begin,
                end: moved(q.end),
            });
        }
        out
    }
}
