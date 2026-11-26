//! Page geometry: shaped blocks, hit testing, caret and selection shapes.
//! Coordinates are relative to the top-left of the page content.
use crate::display::Display;
use crate::style::BlockStyle;
use folio_doc::BlockKind;
use folio_edit::{Editor, Pos, Selection};
use gpui::{Bounds, Pixels, Point, Window, WrappedLine, point, px, size};

pub struct Line {
    pub wrapped: WrappedLine,
    /// Display offset where this line starts.
    pub start: usize,
    /// Top of the line, relative to the block.
    pub top: Pixels,
}

pub struct Gutter {
    pub marker: crate::markers::Marker,
    /// Centre of the marker: x in the text column, y from the block top.
    pub center: Point<Pixels>,
    pub size: Pixels,
    pub checkbox: bool,
}

pub struct BlockLayout {
    pub block: usize,
    pub top: Pixels,
    pub left: Pixels,
    pub line_height: Pixels,
    pub height: Pixels,
    pub lines: Vec<Line>,
    pub display: Display,
    pub editable: bool,
    pub gutter: Option<Gutter>,
    pub chips: Vec<crate::chips::Chip>,
    pub style: BlockStyle,
    /// Drawn in a box: code.
    pub boxed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Bias {
    Before,
    After,
    Nearest,
}

#[derive(Default)]
pub struct PageLayout {
    pub blocks: Vec<BlockLayout>,
    /// What each block's layout was made from, to reuse it next frame.
    keys: Vec<u64>,
    pub height: Pixels,
    pub width: Pixels,
    pub quotes: Vec<QuoteSpan>,
    /// Where delimiters are revealed, and the marks typing there gets.
    reveal: Option<(Pos, Vec<folio_doc::MarkKind>)>,
}

/// The vertical extent of a quote or callout, for its bar or box.
pub struct QuoteSpan {
    pub top: Pixels,
    pub bottom: Pixels,
    /// Left edge, relative to the text column.
    pub x: Pixels,
    pub callout: bool,
}

/// Everything a block's layout depends on, hashed: the block, its
/// neighbours where they matter (a planning line shown on its heading),
/// quote depth, fold, delimiters revealed in it, the source line.
fn block_key(
    editor: &Editor,
    i: usize,
    depth: usize,
    fold: crate::shape::Fold,
    reveal: Option<Pos>,
    expanded: &std::collections::HashSet<usize>,
    common: u64,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let blocks = &editor.doc.blocks;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    common.hash(&mut h);
    let b = &blocks[i];
    format!("{:?}{:?}{:?}", b.kind, b.source, b.trailing).hash(&mut h);
    for j in [i.wrapping_sub(1), i + 1] {
        if let Some(n) = blocks.get(j)
            && matches!(n.kind, BlockKind::Heading(_) | BlockKind::Planning(_))
        {
            format!("{:?}", n.kind).hash(&mut h);
        }
    }
    depth.hash(&mut h);
    format!("{fold:?}").hash(&mut h);
    reveal
        .filter(|p| p.block == i)
        .map(|p| (p.offset, format!("{:?}", editor.typing_marks())))
        .hash(&mut h);
    expanded.contains(&i).hash(&mut h);
    let source = editor.source_line();
    (source == Some(i), source == Some(i.wrapping_sub(1))).hash(&mut h);
    h.finish()
}

/// Consecutive `#+…` settings lines fold behind their first line.
fn settings_folds(
    editor: &Editor,
    expanded: &std::collections::HashSet<usize>,
) -> Vec<crate::shape::Fold> {
    use crate::shape::Fold;
    let setting = |b: &folio_doc::Block| match &b.kind {
        BlockKind::Keyword(k) => {
            !["title", "filetags"].contains(&k.key.to_ascii_lowercase().as_str())
        }
        _ => false,
    };
    let blocks = &editor.doc.blocks;
    let mut folds = vec![Fold::None; blocks.len()];
    let mut i = 0;
    while i < blocks.len() {
        if !setting(&blocks[i]) {
            i += 1;
            continue;
        }
        let n = blocks[i..].iter().take_while(|b| setting(b)).count();
        folds[i] = Fold::Lead(n);
        if !expanded.contains(&i) {
            for f in &mut folds[i + 1..i + n] {
                *f = Fold::Hidden;
            }
        }
        i += n;
    }
    folds
}

/// Indent per level of quote nesting.
pub const QUOTE_INDENT: f32 = 22.;

pub const PAD_TOP: f32 = 40.;

impl PageLayout {
    /// Lay out every block. `reveal` shows Org delimiters around the marks
    /// at that position.
    pub fn compute(
        editor: &Editor,
        width: Pixels,
        window: &Window,
        reveal: Option<Pos>,
        expanded: &std::collections::HashSet<usize>,
        previous: PageLayout,
    ) -> Self {
        let cx = crate::shape::Ctx {
            editor,
            window,
            width,
            reveal,
            todo: folio_org::TodoKeywords::of(&editor.doc),
            today: chrono::Local::now().date_naive(),
            expanded,
        };
        let folds = settings_folds(editor, expanded);
        // Blocks laid out last frame from the same inputs are kept: typing
        // reshapes one block, not the note.
        let mut reuse: std::collections::HashMap<u64, Vec<BlockLayout>> = Default::default();
        for (k, b) in previous.keys.into_iter().zip(previous.blocks).rev() {
            reuse.entry(k).or_default().push(b);
        }
        let common = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            format!("{:?}{:?}{}", cx.todo, cx.today, f32::from(width)).hash(&mut h);
            h.finish()
        };
        let mut keys = Vec::with_capacity(editor.doc.blocks.len());
        let mut y = px(PAD_TOP);
        let mut blocks = Vec::with_capacity(editor.doc.blocks.len());
        let mut quotes = Vec::new();
        let mut open: Vec<(Pixels, bool)> = Vec::new();
        for (i, fold) in folds.iter().enumerate() {
            let kind = &editor.doc.blocks[i].kind;
            if let BlockKind::End(_) = kind
                && let Some((top, callout)) = open.pop()
            {
                let x = px(QUOTE_INDENT * open.len() as f32);
                quotes.push(QuoteSpan {
                    top,
                    bottom: y,
                    x,
                    callout,
                });
            }
            let key = block_key(editor, i, open.len(), *fold, reveal, expanded, common);
            keys.push(key);
            let mut b = match reuse.get_mut(&key).and_then(Vec::pop) {
                Some(b) => b,
                None => crate::shape::shape(&cx, i, open.len(), *fold),
            };
            b.block = i;
            if i > 0 {
                y += b.style.above;
            }
            b.top = y;
            if let BlockKind::Begin(_) = kind {
                let first = editor.doc.blocks.get(i + 1).and_then(folio_edit::text);
                let callout =
                    first.is_some_and(|t| t.text.starts_with("[!") && t.text.contains(']'));
                open.push((y, callout));
            }
            y += b.height;
            // Room below a code box.
            if b.boxed {
                y += px(12.);
            }
            let blank = editor.doc.blocks[i].trailing.matches('\n').count().min(2);
            y += px(blank as f32 * 9.);
            blocks.push(b);
        }
        Self {
            blocks,
            keys,
            height: y + px(160.),
            width,
            quotes,
            reveal: reveal.map(|p| (p, editor.typing_marks())),
        }
    }

    /// The timestamp in text under a point.
    pub fn timestamp_at(&self, editor: &Editor, p: Point<Pixels>) -> Option<Pos> {
        let b = self
            .blocks
            .iter()
            .find(|b| b.editable && b.top <= p.y && p.y < b.top + b.height)?;
        let local = p - point(b.left, b.top);
        let line = b.lines.iter().rev().find(|l| l.top <= local.y)?;
        let at = point(local.x, local.y - line.top);
        let d = line.start + line.wrapped.index_for_position(at, b.line_height).ok()?;
        let (m, _) = b.display.atoms().find(|(_, r)| r.start <= d && d < r.end)?;
        let rich = editor.rich(b.block);
        let n = rich.text[..m].matches(folio_doc::ATOM).count();
        matches!(rich.atoms.get(n)?.kind, folio_doc::AtomKind::Timestamp(_))
            .then_some(Pos::new(b.block, m))
    }

    /// The chip under a point, with its block.
    pub fn chip_at(&self, p: Point<Pixels>) -> Option<(usize, crate::chips::ChipKind)> {
        let b = self
            .blocks
            .iter()
            .find(|b| b.top <= p.y && p.y < b.top + b.height.max(px(1.)))?;
        let local = p - point(px(0.), b.top);
        b.chips
            .iter()
            .find(|c| c.bounds.contains(&local))
            .map(|c| (b.block, c.kind.clone()))
    }

    pub fn block(&self, i: usize) -> Option<&BlockLayout> {
        self.blocks.get(i).filter(|b| b.block == i)
    }

    /// Position at a point. Points in gaps or on non-editable blocks
    /// resolve to a neighbouring editable block according to `bias`.
    pub fn hit(&self, editor: &Editor, p: Point<Pixels>, bias: Bias) -> Pos {
        let end_of = |i: usize| Pos::new(i, editor.len(i));
        let Some(i) = self.blocks.iter().position(|b| p.y < b.top + b.height) else {
            return editor
                .prev_editable(self.blocks.len())
                .map_or(editor.sel.head, end_of);
        };
        let b = &self.blocks[i];
        if b.editable && p.y >= b.top {
            return Pos::new(i, b.offset_at(p - point(b.left, b.top)));
        }
        let next = if b.editable {
            Some(i)
        } else {
            editor.next_editable(i)
        };
        let prev = editor.prev_editable(i);
        let pick_prev = match bias {
            Bias::Before => prev.is_some(),
            Bias::After => next.is_none(),
            Bias::Nearest => match (prev, next) {
                (Some(pi), Some(ni)) => {
                    let pb = &self.blocks[pi];
                    p.y - (pb.top + pb.height) < self.blocks[ni].top - p.y
                }
                (prev, _) => prev.is_some(),
            },
        };
        match (pick_prev, prev, next) {
            (true, Some(pi), _) => end_of(pi),
            (_, _, Some(ni)) => Pos::new(ni, 0),
            _ => editor.sel.head,
        }
    }

    /// Caret position and height, in page coordinates.
    pub fn caret(&self, pos: Pos) -> Option<(Point<Pixels>, Pixels)> {
        let b = self.block(pos.block)?;
        let d = match &self.reveal {
            Some((at, typing)) if *at == pos => b.display.caret(pos.offset, typing),
            _ => b.display.to_display(pos.offset),
        };
        let (line, local) = b.line_at(d);
        let p = line.wrapped.position_for_index(local, b.line_height)?;
        Some((point(b.left + p.x, b.top + line.top + p.y), b.line_height))
    }

    /// Up or Down from `pos`, keeping `goal_x`.
    pub fn vertical(&self, editor: &Editor, pos: Pos, goal_x: Pixels, down: bool) -> Pos {
        let Some((p, h)) = self.caret(pos) else {
            return pos;
        };
        let mut y = if down { p.y + h + px(1.) } else { p.y - px(1.) };
        // Below a block's last text row (chips may sit there): the next
        // block.
        if down
            && let Some(b) = self.block(pos.block)
            && y >= b.top + b.text_bottom()
        {
            y = b.top + b.height + px(1.);
        }
        // Above a block's first text row (a code block's label sits there):
        // the block before.
        if !down
            && let Some(b) = self.block(pos.block)
            && y < b.top + b.lines.first().map_or(px(0.), |l| l.top)
        {
            y = b.top - px(1.);
        }
        if y < px(0.) {
            return Pos::new(pos.block, 0);
        }
        let bias = if down { Bias::After } else { Bias::Before };
        let hit = self.hit(editor, point(goal_x, y), bias);
        if let Some(b) = self.block(hit.block)
            && hit.block != pos.block
        {
            // Entering a block: land on its first or last row at goal_x.
            let row_y = if down {
                b.top
            } else {
                b.top + b.text_bottom() - b.line_height / 2.
            };
            return Pos::new(
                hit.block,
                b.offset_at(point(goal_x - b.left, row_y - b.top)),
            );
        }
        if hit == pos {
            // Already at the edge of this block: on to the next text above
            // or below, past blocks that hold none (results, tables, …).
            let edge = if down {
                Pos::new(pos.block, editor.len(pos.block))
            } else {
                Pos::new(pos.block, 0)
            };
            if edge != pos {
                return edge;
            }
            let next = if down {
                editor.next_editable(pos.block).map(|b| Pos::new(b, 0))
            } else {
                editor
                    .prev_editable(pos.block)
                    .map(|b| Pos::new(b, editor.len(b)))
            };
            return next.unwrap_or(edge);
        }
        hit
    }

    /// Start or end of the visual row containing `pos`.
    pub fn row_edge(&self, pos: Pos, end: bool) -> Pos {
        let Some(b) = self.block(pos.block) else {
            return pos;
        };
        let d = b.display.to_display(pos.offset);
        let (line, local) = b.line_at(d);
        let rows = row_starts(&line.wrapped);
        let row = rows.iter().rposition(|&r| r <= local).unwrap_or(0);
        let edge = if end {
            rows.get(row + 1).copied().unwrap_or(line.wrapped.len())
        } else {
            rows[row]
        };
        Pos::new(pos.block, b.display.to_model(line.start + edge))
    }

    /// Selection rectangles in page coordinates.
    pub fn selection(&self, sel: &Selection, editor: &Editor) -> Vec<Bounds<Pixels>> {
        let mut out = Vec::new();
        if sel.is_empty() {
            return out;
        }
        for b in &self.blocks {
            let Some(range) = sel.range_in(b.block, editor.len(b.block)) else {
                continue;
            };
            if !b.editable {
                let r = Bounds::new(point(b.left, b.top), size(px(6.), b.height));
                out.push(r);
                continue;
            }
            let past_end = sel.end().block > b.block;
            let r = b.display.range_to_display(range);
            for line in &b.lines {
                let len = line.wrapped.len();
                let (a, z) = (r.start.max(line.start), r.end.min(line.start + len));
                let runs_past = past_end || r.end > line.start + len;
                if a > z || (a == z && !runs_past) || line.start > r.end {
                    continue;
                }
                let rows = row_starts(&line.wrapped);
                for (k, &rs) in rows.iter().enumerate() {
                    let re = rows.get(k + 1).copied().unwrap_or(len);
                    let (la, lz) = (a - line.start, z - line.start);
                    if lz < rs || la > re || (la == re && k + 1 < rows.len()) {
                        continue;
                    }
                    let y = line.top + b.line_height * k as f32;
                    let x0 = if la <= rs {
                        px(0.)
                    } else {
                        line.wrapped
                            .position_for_index(la, b.line_height)
                            .map_or(px(0.), |p| p.x)
                    };
                    let end_x = |i: usize| {
                        line.wrapped
                            .position_for_index(i, b.line_height)
                            .map_or(px(0.), |p| p.x)
                    };
                    let mut x1 = if lz >= re { end_x(re) } else { end_x(lz) };
                    if lz >= re && (runs_past || k + 1 < rows.len()) {
                        x1 += px(6.);
                    }
                    out.push(Bounds::from_corners(
                        point(b.left + x0, b.top + y),
                        point(b.left + x1, b.top + y + b.line_height),
                    ));
                }
            }
        }
        out
    }
}

/// Display offsets where visual rows of a line start.
pub fn row_starts(line: &WrappedLine) -> Vec<usize> {
    let mut rows = vec![0];
    for wb in line.wrap_boundaries() {
        let run = &line.runs()[wb.run_ix];
        rows.push(run.glyphs[wb.glyph_ix].index);
    }
    rows
}

impl BlockLayout {
    /// Line containing display offset `d`, and the offset within it.
    /// Bottom of the last row of text, from the block top; chips may
    /// follow below it.
    pub fn text_bottom(&self) -> Pixels {
        self.lines.last().map_or(self.height, |l| {
            l.top + l.wrapped.size(self.line_height).height
        })
    }

    pub fn line_at(&self, d: usize) -> (&Line, usize) {
        let k = self.lines.iter().rposition(|l| l.start <= d).unwrap_or(0);
        let line = &self.lines[k];
        (line, (d - line.start).min(line.wrapped.len()))
    }

    /// Model offset at a point relative to the block's text origin.
    pub fn offset_at(&self, p: Point<Pixels>) -> usize {
        let k = self.lines.iter().rposition(|l| l.top <= p.y).unwrap_or(0);
        let Some(line) = self.lines.get(k) else {
            return 0;
        };
        let local = point(p.x, (p.y - line.top).max(px(0.)));
        let i = match line
            .wrapped
            .closest_index_for_position(local, self.line_height)
        {
            Ok(i) | Err(i) => i,
        };
        self.display.to_model(line.start + i)
    }
}
