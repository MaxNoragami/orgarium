//! Shaping one block: text lines, list bullets, metadata chips, folds.
use crate::chips::{self, Chip, ChipKind};
use crate::display::Display;
use crate::layout::{BlockLayout, Gutter, Line, QUOTE_INDENT};
use crate::markers::Marker;
use crate::prefix::{mute_prefix, source_prefix};
use crate::style::{self, BlockStyle};
use chrono::NaiveDate;
use gpui::{Pixels, ShapedLine, SharedString, TextRun, Window, point, px};
use org_edit::{Editor, Pos};
use org_model::{BlockKind, DrawerBody, PlanningKind, When};
use org_syntax::TodoKeywords;
use std::collections::HashSet;

/// What every block's shaping needs to know about the page.
pub(crate) struct Ctx<'a> {
    pub editor: &'a Editor,
    pub window: &'a Window,
    pub width: Pixels,
    pub reveal: Option<Pos>,
    pub todo: TodoKeywords,
    pub today: NaiveDate,
    /// Blocks whose fold is open.
    pub expanded: &'a HashSet<usize>,
}

pub(crate) fn shape_one(
    window: &Window,
    text: String,
    style: &BlockStyle,
    color: gpui::Hsla,
) -> ShapedLine {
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

fn empty(i: usize, style: BlockStyle) -> BlockLayout {
    BlockLayout {
        block: i,
        top: px(0.),
        left: px(0.),
        line_height: px(0.),
        height: px(0.),
        lines: Vec::new(),
        display: Display::default(),
        editable: false,
        gutter: None,
        chips: Vec::new(),
        boxed: false,
        style: BlockStyle {
            above: px(0.),
            ..style
        },
    }
}

/// Chips in a row from `x`, centred vertically on `middle`.
fn row(chips: Vec<Chip>, x: Pixels, middle: Pixels) -> (Vec<Chip>, Pixels) {
    let y = middle - px(chips::HEIGHT) / 2.;
    let mut at = x;
    let placed = chips
        .into_iter()
        .map(|c| {
            let w = c.width();
            let c = c.at(at, y);
            at += w + px(chips::GAP);
            c
        })
        .collect();
    (placed, at)
}

/// Chips for a planning line: one per SCHEDULED/DEADLINE/CLOSED stamp.
fn planning(cx: &Ctx, i: usize, p: &org_model::Planning) -> Vec<Chip> {
    let done = cx
        .editor
        .heading_of(i)
        .and_then(|h| cx.editor.heading(h))
        .and_then(|h| h.keyword.as_deref())
        .is_some_and(|k| cx.todo.is_done(k));
    p.items
        .iter()
        .enumerate()
        .map(|(n, item)| {
            let date = match &item.stamp.when {
                When::At(m) | When::Range(m, _) => Some(m.date),
                When::Diary(_) => None,
            };
            let name = match item.kind {
                PlanningKind::Deadline => "Deadline",
                PlanningKind::Scheduled => "Scheduled",
                PlanningKind::Closed => "Closed",
            };
            let colors = match (item.kind, date) {
                (PlanningKind::Closed, _) => chips::neutral(),
                (_, Some(d)) if !done && d < cx.today => chips::overdue(),
                (_, Some(d)) if !done && d == cx.today => chips::due_today(),
                _ => chips::date(),
            };
            let (day, tail) = crate::dates::parts(&item.stamp, cx.today);
            Chip::new(
                cx.window,
                format!("{name} {day}"),
                ChipKind::Planning(n),
                colors,
            )
            .with_tail(cx.window, tail)
        })
        .collect()
}

/// The chips of the planning line right under heading `i`, shown on the
/// heading's own line.
fn inline_planning(cx: &Ctx, i: usize) -> Option<Vec<Chip>> {
    match &cx.editor.doc.blocks.get(i + 1)?.kind {
        BlockKind::Planning(p) if planning_inline(cx, i) => Some(planning(cx, i + 1, p)),
        _ => None,
    }
}

/// Is block `i` a heading whose planning line shows on its own line?
fn planning_inline(cx: &Ctx, i: usize) -> bool {
    let blocks = &cx.editor.doc.blocks;
    matches!(blocks[i].kind, BlockKind::Heading(_))
        && matches!(
            blocks.get(i + 1).map(|b| &b.kind),
            Some(BlockKind::Planning(_))
        )
        && cx.editor.source_line() != Some(i)
}

/// The folded summary of a drawer, e.g. `⋯ id` or `logbook · 3`.
fn drawer_summary(d: &org_model::Drawer) -> String {
    match &d.body {
        DrawerBody::Properties(props) => {
            let keys: Vec<String> = props.iter().map(|p| p.key.to_lowercase()).collect();
            format!("⋯ {}", keys.join(" · "))
        }
        DrawerBody::Lines(lines) => {
            format!("{} · {}", d.name.to_lowercase(), lines.lines().count())
        }
    }
}

pub(crate) fn shape(cx: &Ctx, i: usize, depth: usize) -> BlockLayout {
    let (editor, window) = (cx.editor, cx.window);
    let block = &editor.doc.blocks[i];
    let mut style = style::block_style(&block.kind);
    let open = cx.expanded.contains(&i);
    if matches!(block.kind, BlockKind::Begin(_) | BlockKind::End(_)) {
        return empty(i, style);
    }
    style.indent += px(QUOTE_INDENT * depth as f32);
    // A block open as its Org text reads as source, like code.
    if editor.raw_block() == Some(i) {
        style = BlockStyle {
            indent: style.indent,
            above: style.above,
            ..style::block_style(&BlockKind::Verbatim(Default::default()))
        };
    }
    // A heading line open as Org source keeps its heading's size.
    let source_level = (editor.source_line() == Some(i))
        .then(|| org_edit::text(block))
        .flatten()
        .map(|t| t.text.bytes().take_while(|b| *b == b'*').count())
        .filter(|n| *n > 0);
    if let Some(level) = source_level {
        style = BlockStyle {
            indent: style.indent,
            ..style::heading(level)
        };
    }
    // Where the line starts, before any chips push the text right.
    let line_start = style.indent;
    let mut chips = Vec::new();
    let mut header = px(0.);
    let right = px(0.);
    // Chips that flow after the text, wrapping to new rows as needed.
    let mut after: Vec<Chip> = Vec::new();
    match &block.kind {
        BlockKind::Heading(h) => {
            let mut left = Vec::new();
            if let Some(k) = &h.keyword {
                left.push(Chip::new(
                    window,
                    k.clone(),
                    ChipKind::Todo,
                    chips::todo(k, cx.todo.is_done(k)),
                ));
            }
            if let Some(p) = h.priority {
                left.push(Chip::new(
                    window,
                    p.to_string(),
                    ChipKind::Priority,
                    chips::priority(p),
                ));
            }
            let middle = optical_middle(window, &style, 0.34);
            let (placed, end) = row(left, style.indent, middle);
            if !placed.is_empty() {
                style.indent = end + px(2.);
            }
            chips.extend(placed);
            let tags: Vec<Chip> = h
                .tags
                .iter()
                .enumerate()
                .map(|(n, t)| Chip::new(window, t.clone(), ChipKind::Tags(n), chips::neutral()))
                .collect();
            // Tags, then the planning dates, follow the title where they
            // are written, not flushed to the far edge: typing at the end
            // of a title, they stay next to it.
            after = tags;
            after.extend(inline_planning(cx, i).unwrap_or_default());
        }
        BlockKind::Planning(_) if i > 0 && planning_inline(cx, i - 1) => {
            return empty(i, style);
        }
        BlockKind::Planning(p) => {
            let (placed, _) = row(
                planning(cx, i, p),
                style.indent,
                px(chips::HEIGHT + 6.) / 2.,
            );
            let mut b = empty(i, style);
            b.chips = placed;
            b.height = px(chips::HEIGHT + 6.);
            b.style.above = px(2.);
            return b;
        }
        // A setting: its key as a muted label in the left column, its
        // value as text, like a page property.
        BlockKind::Keyword(k) => {
            let label = Chip::new(
                window,
                k.key.to_lowercase(),
                ChipKind::Label,
                chips::setting(),
            );
            let mid = optical_middle(window, &style, 0.21);
            chips.push(label.at(px(-chips::text_pad()), mid - px(chips::HEIGHT) / 2.));
        }
        // A code block: its language over the code, its fences hidden;
        // with its opening line open, that line is the label's place.
        BlockKind::Verbatim(v) if editor.source_line() != Some(i) => {
            let name = v.language().map_or_else(|| v.kind(), str::to_owned);
            let chip = Chip::new(window, name, ChipKind::Lang, chips::neutral());
            chips.push(chip.at(style.indent, px(4.)));
            header = px(chips::HEIGHT + 8.);
        }
        BlockKind::Drawer(d) => {
            let chip = Chip::new(window, drawer_summary(d), ChipKind::Fold, chips::neutral());
            chips.push(chip.at(style.indent, px(2.)));
            header = px(chips::HEIGHT + 6.);
        }
        _ => {}
    }
    // Drawers and settings fold behind their header chip; code shows.
    let folded = header > px(0.) && !open && !matches!(block.kind, BlockKind::Verbatim(_));
    let (display, runs, editable) = match org_edit::text(block) {
        Some(rich) => {
            let reveal = cx.reveal.filter(|p| p.block == i).map(|p| p.offset);
            let display = Display::with_reveal(rich, reveal);
            let mut runs = style::runs(rich, &display, &style);
            if source_level.is_some() {
                mute_prefix(&mut runs, source_prefix(&rich.text));
            }
            let code_line = editor.code_source_len(i);
            if code_line > 0 {
                mute_prefix(&mut runs, code_line);
            }
            (display, runs, true)
        }
        None if folded => (Display::default(), Vec::new(), false),
        None => {
            let source = block
                .source
                .clone()
                .unwrap_or_else(|| org_syntax::write(&single(block)));
            let text = source.trim_end_matches('\n').to_owned();
            let display = Display {
                text,
                inserts: vec![],
            };
            let runs = style::runs(&Default::default(), &display, &style);
            (display, runs, false)
        }
    };
    let left = style.indent;
    let mut lines = Vec::new();
    let mut top = header;
    if !folded {
        let wrap = (cx.width - left - right - px(8.)).max(px(40.));
        let text = SharedString::from(display.text.clone());
        let shaped = window
            .text_system()
            .shape_text(text, style.size, &runs, Some(wrap), None);
        let mut start = 0;
        for wrapped in shaped.unwrap_or_default() {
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
    }
    // Body text is mostly lowercase: centre on its middle. Headings start
    // with or are capitals: centre on those.
    let middle = optical_middle(window, &style, 0.21);
    let cap_middle = optical_middle(window, &style, 0.34);
    if !after.is_empty() && !folded {
        let (mut y, end) = match lines.last() {
            Some(l) => {
                let at = l
                    .wrapped
                    .position_for_index(l.wrapped.len(), style.line_height)
                    .unwrap_or_default();
                (l.top + at.y, left + at.x)
            }
            None => (header, left),
        };
        let mut x = end + px(10.);
        for chip in after {
            let w = chip.width();
            if x + w > cx.width && x > left {
                x = left;
                y += style.line_height;
            }
            chips.push(chip.at(x, y + cap_middle - px(chips::HEIGHT) / 2.));
            x += w + px(chips::GAP);
        }
        top = top.max(y + style.line_height);
    }
    let gutter = match &block.kind {
        BlockKind::ListItem(item) => {
            let depth = item.indent.len() / 2;
            let (marker, size) = match item.checkbox() {
                Some(state) => (Marker::Check(state), px(13.)),
                None if item.ordered() => {
                    let label = shape_one(window, item.bullet().to_owned(), &style, style::muted());
                    (Marker::Number(Box::new(label)), px(0.))
                }
                None => (Marker::Bullet(depth), px(11.)),
            };
            let (x, y) = match marker {
                Marker::Number(_) => (left - px(8.), style.line_height / 2.),
                _ => (left - px(14.), middle),
            };
            let checkbox = item.checkbox().is_some();
            Some(Gutter {
                marker,
                center: point(x, y),
                size,
                checkbox,
            })
        }
        BlockKind::Heading(h) => {
            let size = px(14. - 1. * (h.level.min(4) as f32 - 1.));
            let center = point(line_start - px(BULLET_COLUMN), cap_middle);
            Some(Gutter {
                marker: Marker::Heading(h.level),
                center,
                size,
                checkbox: false,
            })
        }
        _ => None,
    };
    let height = if folded {
        header
    } else {
        top.max(header + style.line_height)
    };
    BlockLayout {
        block: i,
        top: px(0.),
        left,
        line_height: style.line_height,
        height,
        lines,
        display,
        editable,
        gutter,
        chips,
        boxed: matches!(block.kind, BlockKind::Verbatim(_)),
        style,
    }
}

/// The column heading bullets are centred on, left of the text.
pub(crate) const BULLET_COLUMN: f32 = 18.;

/// Height above the baseline at `fraction` of the font size, from the
/// block top: about 0.21 is the middle of lowercase letters, 0.34 of
/// capitals. Margin markers and chips are centred there. The baseline
/// comes from the block's own font, so it holds still while text changes.
pub(crate) fn optical_middle(window: &Window, style: &BlockStyle, fraction: f32) -> Pixels {
    let font = gpui::Font {
        weight: style.weight,
        ..gpui::font(style.family)
    };
    let ts = window.text_system();
    let id = ts.resolve_font(&font);
    // Font tables give the descent as a negative number; GPUI's line
    // layout uses its size.
    let (ascent, descent) = (ts.ascent(id, style.size), ts.descent(id, style.size).abs());
    // GPUI centres the font's ascent and descent in the line box.
    let baseline = (style.line_height - ascent - descent) / 2. + ascent;
    baseline - style.size * fraction
}

fn single(block: &org_model::Block) -> org_model::Document {
    let mut b = block.clone();
    b.trailing.clear();
    org_model::Document {
        blocks: vec![b],
        final_newline: true,
        ..Default::default()
    }
}
