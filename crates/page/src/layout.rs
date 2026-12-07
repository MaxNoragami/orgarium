//! The page laid out from the note's text: each block's shown text shaped into rows, blank lines as rows of their own, and the geometry that caret, clicks, Up/Down and selection share. After an edit only the blocks it changed are laid out again; those below move.
pub use super::block::Block;
use super::block::{Pass, Place, glyph, shape};
use super::breaker::Caches;
use super::down::Down;
use crate::style;
use gpui::{Pixels, Window, px};
use org_text::{Deco, DecoKind, Indent, Look, Note, Reveal};

/// How far a quote's text sits inside its card, and a nested card inside its own.
pub const QUOTE_INDENT: f32 = 16.;

pub const PAD_TOP: f32 = 40.;

/// The card behind a quote, center, or special block: from the top of its opening fence to the bottom of its closing fence, whose rows are its padding.
pub struct QuoteCard {
    pub top: Down,
    pub bottom: Down,
    /// Left and right edges, relative to the text column: around its text, as `quotes::card` puts them.
    pub x: Pixels,
    pub right: Pixels,
    /// How many cards it lies inside, as drawn: its tint's shade.
    pub shade: usize,
    /// The blocks that open and close it.
    pub(crate) begin: usize,
    pub(crate) end: usize,
    /// List-item indentation holding this quote, if any (ignoring bare spaces outside a list).
    pub(crate) list_indent: Option<Pixels>,
}

impl TextLayout {
    /// The innermost quote card under point `p` in the page.
    pub(crate) fn quote_under(&self, p: gpui::Point<Pixels>) -> Option<&QuoteCard> {
        (self.quotes.iter())
            .filter(|q| q.top.px() <= p.y && p.y < q.bottom.px() && q.x <= p.x && p.x < q.right)
            .max_by_key(|q| q.shade)
    }
}

/// A blank line: a row where the caret can be, at `source`.
pub struct Gap {
    pub source: usize,
    /// Left edge of the row in the column, matching text typed there inside any open quotes.
    pub left: Pixels,
    /// Where it starts down the page, as drawn: always `down` in pixels.
    pub top: Pixels,
    pub(crate) down: Down,
    pub height: Pixels,
    pub glyph: (Pixels, Pixels),
}

#[derive(Default)]
pub struct TextLayout {
    pub blocks: Vec<Block>,
    pub gaps: Vec<Gap>,
    /// The quote cards, in the order of the blocks that open them.
    pub quotes: Vec<QuoteCard>,
    pub height: Pixels,
    /// Where the page ends, below its last row.
    end: Down,
    pub width: Pixels,
    pub revealed: Reveal,
    revision: u64,
    ids: Vec<u64>,
    /// The length of the text and its leading blank lines, as laid out.
    len: usize,
    leading: String,
    final_newline: bool,
    pub(crate) today: chrono::NaiveDate,
    caches: Caches,
    /// How many rows the page has looked at, to find one or to paint, so far.
    #[cfg(feature = "probes")]
    pub(crate) looked: std::cell::Cell<usize>,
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
    /// How many blocks keep their ids from the start of the note and from its end.
    pub same: (usize, usize),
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

/// The list-item indentation of a block, ignoring bare leading spaces outside a list.
pub(crate) fn list_indent_x(decos: &[Deco]) -> Option<Pixels> {
    let indent = decos.iter().find_map(|d| match d.kind {
        DecoKind::Indent(n) => Some(n),
        _ => None,
    })?;
    (indent.items > 0).then(|| px(ITEM_INDENT * indent.items as f32))
}

/// How a block is set, from its block decorations.
pub(crate) fn look(decos: &[Deco]) -> Look {
    let look = decos.iter().find_map(|d| match d.kind {
        DecoKind::Look(l) => Some(l),
        _ => None,
    });
    look.unwrap_or(Look::Paragraph)
}

/// Blank lines from `from` up to `to` (exclusive), each an offset.
pub(crate) fn blank_lines(text: &str, from: usize, to: usize) -> impl Iterator<Item = usize> + '_ {
    text[from..to].split_inclusive('\n').scan(from, |at, s| {
        let start = *at;
        *at += s.len();
        Some(start)
    })
}

#[cfg(feature = "probes")]
thread_local! {
    static BLOCK_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many blocks this thread's layouts have laid out, kept, or moved so far (for tests and tools).
#[cfg(feature = "probes")]
pub fn block_work() -> usize {
    BLOCK_WORK.with(std::cell::Cell::get)
}

#[cfg(feature = "probes")]
fn worked(n: usize) {
    BLOCK_WORK.with(|w| w.set(w.get() + n));
}

#[cfg(not(feature = "probes"))]
fn worked(_: usize) {}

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
        let old_end = |a: usize| {
            let k = self.blocks.partition_point(|b| b.source.start <= a);
            Some(self.blocks.get(k.checked_sub(1)?)?.source.end)
        };
        let new_end = |a: usize| Some(note.block(note.block_holding(a)?)?.1.end);
        let pass = Pass {
            width,
            today,
            caches: &caches,
            wide: (
                super::reuse::wide(&self.revealed, old_end),
                super::reuse::wide(reveal, new_end),
            ),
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
                same: (0, 0),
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
        self.final_newline = note.doc().final_newline;
        self.revealed.clone_from(reveal);
        self.caches = caches;
    }

    /// The blocks an edit or a change of what is revealed reaches: from the first whose id changed to the last, and the blocks revealed before or now, from the first a revealed range touches to the last. A block keeps its id only while it and the blank lines after it stay the same, so the blocks before the span stay where they were, and those after it move by the edit alone.
    fn span(&self, note: &Note, reveal: &Reveal) -> Span {
        let (old_n, new_n) = (self.blocks.len(), note.doc().blocks.len());
        let ids = note.ids();
        let front = same_from_start(&self.ids, ids);
        let start = if note.doc().leading == self.leading {
            front
        } else {
            0
        };
        let kept = if note.doc().final_newline == self.final_newline {
            same_from_end(&self.ids[start..], &ids[start..])
        } else {
            0
        };
        let same = front == old_n && old_n == new_n && start == front && kept == 0;
        let (mut start, mut end) = match same {
            true => (new_n, 0),
            false => (start, new_n - kept),
        };
        let first = start.min(front);
        let old_at = |at: usize| {
            let k = self.blocks.partition_point(|b| b.source.start <= at);
            let k = k.checked_sub(1)?;
            (k < first)
                .then_some(k)
                .or_else(|| (k >= old_n - kept).then(|| k + new_n - old_n))
        };
        let ends = |r: &Reveal| r.iter().flat_map(|&(a, b)| [a, b]).collect::<Vec<_>>();
        let olds = ends(&self.revealed).into_iter().filter_map(old_at);
        let news = ends(reveal)
            .into_iter()
            .filter_map(|a| note.block_holding(a));
        let reached: Vec<usize> = olds.chain(news).collect();
        for k in reached {
            start = start.min(k);
            end = end.max(k + 1);
        }
        let start = start.min(new_n);
        let end = end.min(new_n).max(start);
        Span {
            start,
            old: end + old_n - new_n,
            new: end,
            same: (front, kept),
        }
    }

    /// Lay out `span` of the note again and move what follows it.
    fn relay(&mut self, note: &Note, reveal: &Reveal, span: &Span, pass: &Pass, window: &Window) {
        let text = note.text();
        let (y0, from) = match span.start.checked_sub(1).map(|k| &self.blocks[k]) {
            None => (Down::of(px(PAD_TOP)), 0),
            Some(b) => (super::relay::below(b), (b.source.end + 1).min(text.len())),
        };
        let open: Vec<super::relay::OpenQuote> = (self.quotes.iter())
            .filter(|q| q.begin < span.start && q.end >= span.start)
            .map(|q| super::relay::OpenQuote {
                top: q.top,
                begin: q.begin,
                list_indent: q.list_indent,
            })
            .collect();
        let mut part = super::relay::Part::new(y0, from, open);
        let olds: Vec<Block> = (self.blocks[span.start..span.old].iter_mut())
            .map(|b| std::mem::replace(b, Block::hole()))
            .collect();
        let (front, kept) = span.same;
        let front = front.saturating_sub(span.start);
        let back = span
            .new
            .saturating_sub((note.doc().blocks.len() - kept).max(span.start + front));
        let mut candidates =
            super::reuse::candidates(olds, span.new - span.start, (front, back), |b| {
                b.give_back(pass.caches)
            });
        let was = std::mem::take(&mut self.revealed);
        for i in span.start..span.new {
            let old = candidates.next().flatten();
            part.block(note, i, old, (&was, reveal), pass, window);
        }
        drop(candidates);
        worked(span.new - span.start);
        let next = (span.new < note.doc().blocks.len()).then_some(span.new);
        let next_start = next.map_or(text.len(), |i| {
            note.block(i).map_or(text.len(), |(_, r)| r.start)
        });
        let eof =
            (next.is_none() && (text.is_empty() || text.ends_with('\n'))).then_some(text.len());
        part.gaps_until(text, next_start, eof, pass.width, window);
        self.place(part, span, note, next);
    }

    /// Put the blocks laid out again in place, and move the blocks, blank lines and quote cards after them.
    fn place(
        &mut self,
        mut part: super::relay::Part,
        span: &Span,
        note: &Note,
        next: Option<usize>,
    ) {
        let by_text = note.len() as isize - self.len as isize;
        let gap0 = self.gaps.partition_point(|g| g.source < part.from);
        let (gap1, dy) = match next {
            Some(_) => {
                let b = &self.blocks[span.old];
                let new_top = part.y + Down::of(b.style.above);
                (
                    self.gaps.partition_point(|g| g.source < b.source.start),
                    new_top - b.down,
                )
            }
            None => (self.gaps.len(), Down::default()),
        };
        if dy != Down::default() || by_text != 0 {
            worked(self.blocks.len() - span.old);
            for b in &mut self.blocks[span.old..] {
                b.set_down(b.down + dy);
                b.source = b.source.start.wrapping_add_signed(by_text)
                    ..b.source.end.wrapping_add_signed(by_text);
            }
            for g in &mut self.gaps[gap1..] {
                g.down = g.down + dy;
                g.top = g.down.px();
                g.source = g.source.wrapping_add_signed(by_text);
            }
        }
        self.end = match next {
            Some(_) => self.end + dy,
            None => part.y + Down::of(px(160.)),
        };
        self.height = self.end.px();
        self.quotes = part.quotes(std::mem::take(&mut self.quotes), span, dy);
        self.blocks.splice(span.start..span.old, part.blocks);
        self.gaps.splice(gap0..gap1, part.gaps);
    }
}

/// How many ids `a` and `b` share from the start, compared a run at a time.
fn same_from_start(a: &[u64], b: &[u64]) -> usize {
    let n = a.len().min(b.len());
    let mut i = 0;
    while i + 64 <= n && a[i..i + 64] == b[i..i + 64] {
        i += 64;
    }
    while i < n && a[i] == b[i] {
        i += 1;
    }
    i
}

/// How many ids `a` and `b` share from the end, compared a run at a time.
fn same_from_end(a: &[u64], b: &[u64]) -> usize {
    let n = a.len().min(b.len());
    let (a, b) = (&a[a.len() - n..], &b[b.len() - n..]);
    let mut k = 0;
    while k + 64 <= n && a[n - k - 64..n - k] == b[n - k - 64..n - k] {
        k += 64;
    }
    while k < n && a[n - k - 1] == b[n - k - 1] {
        k += 1;
    }
    k
}

/// The body line box: blank lines are rows of this height, with the caret where body text puts it.
pub(crate) fn body_line(window: &Window) -> (Pixels, (Pixels, Pixels)) {
    let paragraph = style::block_style(Look::Paragraph);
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
    Block::reused(old, &source, place, reveals, pass)
        .unwrap_or_else(|| shape(note, i, reveals.1, place, pass, window))
}
