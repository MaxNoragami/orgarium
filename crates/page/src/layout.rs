//! Page geometry: shaped blocks, hit testing, caret and selection shapes.
//! Coordinates are relative to the top-left of the page content.
use crate::display::Display;
use crate::style::{self, BlockStyle};
use folio_doc::{BlockKind, ListItem};
use folio_edit::{Editor, Pos, Selection};
use gpui::{
    Bounds, Pixels, Point, ShapedLine, SharedString, TextRun, Window, WrappedLine, point, px, size,
};

pub struct Line {
    pub wrapped: WrappedLine,
    /// Display offset where this line starts.
    pub start: usize,
    /// Top of the line, relative to the block.
    pub top: Pixels,
}

pub struct Gutter {
    pub label: ShapedLine,
    pub x: Pixels,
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
    /// Muted text after a heading title (tags).
    pub suffix: Option<ShapedLine>,
    pub style: BlockStyle,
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
    pub height: Pixels,
    pub width: Pixels,
    pub quotes: Vec<QuoteSpan>,
}

/// The vertical extent of a quote or callout, for its bar or box.
pub struct QuoteSpan {
    pub top: Pixels,
    pub bottom: Pixels,
    /// Left edge, relative to the text column.
    pub x: Pixels,
    pub callout: bool,
}

/// Indent per level of quote nesting.
pub const QUOTE_INDENT: f32 = 22.;

pub const PAD_TOP: f32 = 40.;

fn bullet(item: &ListItem, depth: usize) -> String {
    match item.checkbox() {
        Some(' ') => "☐".into(),
        Some('-') => "◩".into(),
        Some(_) => "☑".into(),
        None if item.ordered() => item.bullet().to_owned(),
        None => ["•", "◦", "▪"][depth % 3].into(),
    }
}

fn shape_one(window: &Window, text: String, style: &BlockStyle, color: gpui::Hsla) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: gpui::font(style.family),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(SharedString::from(text), style.size, &[run], None)
}

fn shape(
    window: &Window,
    editor: &Editor,
    i: usize,
    width: Pixels,
    reveal: Option<Pos>,
    depth: usize,
) -> BlockLayout {
    let block = &editor.doc.blocks[i];
    let mut style = style::block_style(&block.kind);
    if matches!(block.kind, BlockKind::Begin(_) | BlockKind::End(_)) {
        // Fences are Org syntax; their content shows as a quote instead.
        return BlockLayout {
            block: i,
            top: px(0.),
            left: px(0.),
            line_height: px(0.),
            height: px(0.),
            lines: Vec::new(),
            display: Display::default(),
            editable: false,
            gutter: None,
            suffix: None,
            style: BlockStyle {
                above: px(0.),
                ..style
            },
        };
    }
    style.indent += px(QUOTE_INDENT * depth as f32);
    let (display, runs, editable) = match folio_edit::text(block) {
        Some(rich) => {
            let reveal = reveal.filter(|p| p.block == i).map(|p| p.offset);
            let display = Display::with_reveal(rich, reveal);
            let runs = style::runs(rich, &display, &style);
            (display, runs, true)
        }
        None => {
            let source = block
                .source
                .clone()
                .unwrap_or_else(|| folio_org::write(&single(block)));
            let mut text = source.trim_end_matches('\n').to_owned();
            if let BlockKind::Keyword(k) = &block.kind
                && k.key.eq_ignore_ascii_case("title")
            {
                text = k.value.trim().to_owned();
                style = BlockStyle {
                    size: px(32.),
                    line_height: px(40.),
                    weight: gpui::FontWeight::BOLD,
                    family: style::SERIF,
                    color: style::ink(),
                    above: px(0.),
                    indent: px(0.),
                };
            }
            let display = Display {
                text,
                inserts: vec![],
            };
            let runs = style::runs(&Default::default(), &display, &style);
            (display, runs, false)
        }
    };
    let left = style.indent;
    let wrap = (width - left).max(px(40.));
    let shaped = window
        .text_system()
        .shape_text(
            SharedString::from(display.text.clone()),
            style.size,
            &runs,
            Some(wrap),
            None,
        )
        .unwrap_or_default();
    let mut lines = Vec::new();
    let (mut top, mut start) = (px(0.), 0);
    for wrapped in shaped {
        let h = wrapped
            .size(style.line_height)
            .height
            .max(style.line_height);
        let len = wrapped.len();
        lines.push(Line {
            wrapped,
            start,
            top,
        });
        start += len + 1;
        top += h;
    }
    let gutter = match &block.kind {
        BlockKind::ListItem(item) => {
            let depth = item.indent.len() / 2;
            let label = shape_one(window, bullet(item, depth), &style, style::muted());
            let x = left - px(8.) - label.width;
            Some(Gutter {
                label,
                x,
                checkbox: item.checkbox().is_some(),
            })
        }
        BlockKind::Heading(h) if h.keyword.is_some() || h.priority.is_some() => {
            let mut text = h.keyword.clone().unwrap_or_default();
            if let Some(p) = h.priority {
                text.push_str(&format!(" #{p}"));
            }
            let small = BlockStyle {
                size: px(13.),
                ..style.clone()
            };
            let label = shape_one(window, text.trim().to_owned(), &small, style::accent());
            let x = left - px(10.) - label.width;
            Some(Gutter {
                label,
                x,
                checkbox: false,
            })
        }
        _ => None,
    };
    let suffix = match &block.kind {
        BlockKind::Heading(h) if !h.tags.is_empty() => {
            let small = BlockStyle {
                size: px(13.),
                ..style.clone()
            };
            Some(shape_one(window, h.tags.join("  "), &small, style::muted()))
        }
        _ => None,
    };
    BlockLayout {
        block: i,
        top: px(0.),
        left,
        line_height: style.line_height,
        height: top.max(style.line_height),
        lines,
        display,
        editable,
        gutter,
        suffix,
        style,
    }
}

fn single(block: &folio_doc::Block) -> folio_doc::Document {
    let mut b = block.clone();
    b.trailing.clear();
    folio_doc::Document {
        blocks: vec![b],
        final_newline: true,
        ..Default::default()
    }
}

impl PageLayout {
    /// Lay out every block. `reveal` shows Org delimiters around the marks
    /// at that position.
    pub fn compute(editor: &Editor, width: Pixels, window: &Window, reveal: Option<Pos>) -> Self {
        let mut y = px(PAD_TOP);
        let mut blocks = Vec::with_capacity(editor.doc.blocks.len());
        let mut quotes = Vec::new();
        let mut open: Vec<(Pixels, bool)> = Vec::new();
        for i in 0..editor.doc.blocks.len() {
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
            let mut b = shape(window, editor, i, width, reveal, open.len());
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
            let blank = editor.doc.blocks[i].trailing.matches('\n').count().min(2);
            y += px(blank as f32 * 9.);
            blocks.push(b);
        }
        Self {
            blocks,
            height: y + px(160.),
            width,
            quotes,
        }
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
        let d = b.display.to_display(pos.offset);
        let (line, local) = b.line_at(d);
        let p = line.wrapped.position_for_index(local, b.line_height)?;
        Some((point(b.left + p.x, b.top + line.top + p.y), b.line_height))
    }

    /// Up or Down from `pos`, keeping `goal_x`.
    pub fn vertical(&self, editor: &Editor, pos: Pos, goal_x: Pixels, down: bool) -> Pos {
        let Some((p, h)) = self.caret(pos) else {
            return pos;
        };
        let y = if down { p.y + h + px(1.) } else { p.y - px(1.) };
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
                b.top + b.height - b.line_height / 2.
            };
            return Pos::new(
                hit.block,
                b.offset_at(point(goal_x - b.left, row_y - b.top)),
            );
        }
        if hit == pos {
            return if down {
                Pos::new(pos.block, editor.len(pos.block))
            } else {
                Pos::new(pos.block, 0)
            };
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
