//! The part of the page an edit lays out again: its blocks, the blank lines among them, and the quote cards they close, from the state the blocks above leave.
use super::block::{Pass, Place, block_style};
use super::down::Down;
use super::layout::{
    Block, Gap, QuoteCard, Span, blank_lines, block_at, body_line, indent_x, list_indent_x, look,
};
use gpui::{Pixels, Window, px};
use org_text::{Look, Note, Reveal};

/// An open quote card while relaying a span: where its body starts, its opening block, and the list indentation holding it.
#[derive(Clone, Copy)]
pub struct OpenQuote {
    pub top: Down,
    pub begin: usize,
    pub list_indent: Option<Pixels>,
}

/// Where the page goes on below block `b`.
pub fn below(b: &Block) -> Down {
    let y = b.down + Down::of(b.height);
    if b.boxed() || b.place.look == Look::QuoteClose {
        y + Down::of(px(12.))
    } else {
        y
    }
}

/// Where row `row` of `line` of block `b` starts down the page.
pub fn row_top(b: &Block, line: usize, row: usize) -> Pixels {
    b.top + b.lines[line].top + b.style.line_height * row as f32
}

pub struct Part {
    /// The offset after the block above the part.
    pub from: usize,
    /// How far down the page the part reaches, and the offset it has read to.
    pub y: Down,
    read: usize,
    /// The quotes open here: where each one's body starts, its first block, and the list indentation holding it.
    open: Vec<OpenQuote>,
    pub blocks: Vec<Block>,
    pub gaps: Vec<Gap>,
    closed: Vec<QuoteCard>,
    line: Option<(Pixels, (Pixels, Pixels))>,
}

impl Part {
    pub fn new(top: Down, from: usize, open: Vec<OpenQuote>) -> Self {
        Self {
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
        let (_, source) = note.block(i).expect("a block");
        self.gaps_until(note.text(), source.start, None, pass.width, window);
        let decos = note.block_decorations(i);
        let look = look(&decos);
        let closes = (look == Look::QuoteClose)
            .then(|| self.open.pop())
            .flatten();
        let place = Place {
            depth: self.open.len(),
            indent: indent_x(&decos),
            look,
        };
        let mut b = block_at(note, i, old, place, reveals, pass, window);
        self.y = self.y + Down::of(b.style.above);
        b.set_down(self.y);
        self.y = below(&b);
        if look == Look::QuoteOpen {
            self.open.push(OpenQuote {
                top: b.down,
                begin: i,
                list_indent: list_indent_x(&decos),
            });
        }
        if let Some(open) = closes {
            let list = place.indent.unwrap_or_default();
            let (x, right) = super::quotes::card(place.cards(), list, pass.width);
            let shade = super::quotes::drawn_depth(place.cards(), list, pass.width).max(1) - 1;
            self.closed.push(QuoteCard {
                top: open.top,
                bottom: b.down + Down::of(b.height),
                x,
                right,
                shade,
                begin: open.begin,
                end: i,
                list_indent: open.list_indent,
            });
        }
        self.read = (source.end + 1).min(note.text().len());
        self.blocks.push(b);
    }

    /// A gap row for each blank line from where the part has read up to `to`, and one at `eof`.
    pub fn gaps_until(
        &mut self,
        text: &str,
        to: usize,
        eof: Option<usize>,
        width: Pixels,
        window: &Window,
    ) {
        let (height, glyph) = *self.line.get_or_insert_with(|| body_line(window));
        let place = Place {
            depth: self.open.len(),
            indent: self.open.last().and_then(|q| q.list_indent),
            look: Look::Paragraph,
        };
        let left = block_style(place, width).0.indent;
        for source in blank_lines(text, self.read, to).chain(eof) {
            self.gaps.push(Gap {
                source,
                left,
                top: self.y.px(),
                down: self.y,
                height,
                glyph,
            });
            self.y = self.y + Down::of(height);
        }
    }

    /// The page's quote cards with the part in place of `span`, in the order of the blocks that open them: those above it as they were, those below moved `dy`, and those open across its end closed where they were. `old` is in that order too, so the quotes open across the part come outermost first, as the part's open quotes do.
    pub fn quotes(&mut self, old: Vec<QuoteCard>, span: &Span, dy: Down) -> Vec<QuoteCard> {
        let moved = |i: usize| i + span.new - span.old;
        let mut out = Vec::with_capacity(old.len());
        let mut across = Vec::new();
        for q in old {
            if q.end < span.start {
                out.push(q);
            } else if q.begin >= span.old {
                out.push(QuoteCard {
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
        debug_assert_eq!(across.len(), self.open.len(), "quotes open across the part");
        out.append(&mut self.closed);
        for (open, q) in self.open.iter().zip(across) {
            out.push(QuoteCard {
                top: open.top,
                bottom: q.bottom + dy,
                begin: open.begin,
                end: moved(q.end),
                list_indent: open.list_indent,
                ..q
            });
        }
        out.sort_by_key(|q| q.begin);
        out
    }
}
