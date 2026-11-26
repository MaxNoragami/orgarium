//! Shaping one block: text lines, list bullets, metadata chips, folds.
use crate::chips::{self, Chip, ChipKind};
use crate::display::Display;
use crate::layout::{BlockLayout, Gutter, Line, QUOTE_INDENT};
use crate::markers::Marker;
use crate::style::{self, BlockStyle};
use chrono::NaiveDate;
use folio_doc::{BlockKind, DrawerBody, PlanningKind, When};
use folio_edit::{Editor, Pos};
use folio_org::TodoKeywords;
use gpui::{Pixels, ShapedLine, SharedString, TextRun, Window, point, px};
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

/// How a block takes part in folding.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fold {
    None,
    /// First of `n` settings lines (`#+…` keywords).
    Lead(usize),
    /// A later settings line in a folded group.
    Hidden,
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
        style: BlockStyle {
            above: px(0.),
            ..style
        },
    }
}

/// Chips in a row from `x`, centred on a line of `line_height`.
fn row(chips: Vec<Chip>, x: Pixels, line_height: Pixels) -> (Vec<Chip>, Pixels) {
    let y = (line_height - px(chips::HEIGHT)) / 2.;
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
fn planning(cx: &Ctx, i: usize, p: &folio_doc::Planning) -> Vec<Chip> {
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
            let text = format!("{name} · {}", crate::dates::label(&item.stamp, cx.today));
            Chip::new(cx.window, text, ChipKind::Planning(n), colors)
        })
        .collect()
}

/// The folded summary of a drawer, e.g. `⋯ id` or `logbook · 3`.
fn drawer_summary(d: &folio_doc::Drawer) -> String {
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

pub(crate) fn shape(cx: &Ctx, i: usize, depth: usize, fold: Fold) -> BlockLayout {
    let (editor, window) = (cx.editor, cx.window);
    let block = &editor.doc.blocks[i];
    let mut style = style::block_style(&block.kind);
    let open = cx.expanded.contains(&i);
    if matches!(block.kind, BlockKind::Begin(_) | BlockKind::End(_)) || fold == Fold::Hidden {
        return empty(i, style);
    }
    style.indent += px(QUOTE_INDENT * depth as f32);
    // A heading line open as Org source keeps its heading's size.
    let source_level = (editor.source_line() == Some(i))
        .then(|| folio_edit::text(block))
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
    let mut right = px(0.);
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
            let (placed, end) = row(left, style.indent, style.line_height);
            if !placed.is_empty() {
                style.indent = end + px(2.);
            }
            chips.extend(placed);
            let tags: Vec<Chip> = h
                .tags
                .iter()
                .map(|t| Chip::new(window, t.clone(), ChipKind::Tags, chips::neutral()))
                .collect();
            let total: Pixels = tags.iter().map(|c| c.width() + px(chips::GAP)).sum();
            let (placed, _) = row(tags, cx.width - total + px(chips::GAP), style.line_height);
            right = total;
            chips.extend(placed);
        }
        BlockKind::Planning(p) => {
            let (placed, _) = row(planning(cx, i, p), style.indent, px(chips::HEIGHT + 6.));
            let mut b = empty(i, style);
            b.chips = placed;
            b.height = px(chips::HEIGHT + 6.);
            b.style.above = px(2.);
            return b;
        }
        BlockKind::Keyword(k) if k.key.eq_ignore_ascii_case("filetags") => {
            let tags = k.value.split(':').filter(|t| !t.trim().is_empty());
            let tags = tags.map(|t| {
                Chip::new(
                    window,
                    t.trim().to_owned(),
                    ChipKind::Label,
                    chips::neutral(),
                )
            });
            let (placed, _) = row(tags.collect(), style.indent, px(chips::HEIGHT + 6.));
            let mut b = empty(i, style);
            b.chips = placed;
            b.height = px(chips::HEIGHT + 6.);
            return b;
        }
        BlockKind::Drawer(d) => {
            let chip = Chip::new(window, drawer_summary(d), ChipKind::Fold, chips::neutral());
            chips.push(chip.at(style.indent, px(2.)));
            header = px(chips::HEIGHT + 6.);
        }
        BlockKind::Keyword(_) if matches!(fold, Fold::Lead(_)) => {
            let Fold::Lead(n) = fold else { unreachable!() };
            let chip = Chip::new(window, format!("⚙ {n}"), ChipKind::Fold, chips::neutral());
            chips.push(chip.at(style.indent, px(2.)));
            header = px(chips::HEIGHT + 6.);
        }
        _ => {}
    }
    let folded = header > px(0.) && !open;
    let (display, runs, editable) = match folio_edit::text(block) {
        Some(rich) => {
            let reveal = cx.reveal.filter(|p| p.block == i).map(|p| p.offset);
            let display = Display::with_reveal(rich, reveal);
            let mut runs = style::runs(rich, &display, &style);
            if source_level.is_some() {
                mute_prefix(&mut runs, source_prefix(&rich.text));
            }
            (display, runs, true)
        }
        None if folded => (Display::default(), Vec::new(), false),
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
    let first = lines.first();
    // Body text is mostly lowercase: centre on its middle. Headings start
    // with or are capitals: centre on those.
    let middle = optical_middle(&style, first, 0.21);
    let cap_middle = optical_middle(&style, first, 0.34);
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
        style,
    }
}

/// The column heading bullets are centred on, left of the text.
const BULLET_COLUMN: f32 = 18.;

/// Height above the first line's baseline at `fraction` of the font size,
/// from the block top: about 0.21 is the middle of lowercase letters, 0.34
/// of capitals. Margin markers are centred there.
fn optical_middle(style: &BlockStyle, first: Option<&Line>, fraction: f32) -> Pixels {
    let (ascent, descent) = first.map_or((style.size * 0.8, style.size * 0.2), |l| {
        (l.wrapped.ascent(), l.wrapped.descent())
    });
    // GPUI centres the font's ascent and descent in the line box.
    let baseline = (style.line_height - ascent - descent) / 2. + ascent;
    baseline - style.size * fraction
}

/// Length of `** TODO [#A] ` at the start of a heading's Org line.
fn source_prefix(text: &str) -> usize {
    let stars = text.bytes().take_while(|b| *b == b'*').count();
    let mut end = stars + usize::from(text[stars..].starts_with(' '));
    let rest = &text[end..];
    let word = rest.split(' ').next().unwrap_or("");
    if !word.is_empty() && word.chars().all(|c| c.is_ascii_uppercase()) && rest.len() > word.len() {
        end += word.len() + 1;
    }
    let b = text.as_bytes();
    if b.len() >= end + 5 && &b[end..end + 2] == b"[#" && b[end + 3] == b']' {
        end += 5;
    }
    end.min(text.len())
}

/// Show the first `len` bytes of a run list in the muted color.
fn mute_prefix(runs: &mut Vec<TextRun>, len: usize) {
    let mut out = Vec::with_capacity(runs.len() + 1);
    let mut at = 0;
    for run in runs.drain(..) {
        let whole = run.len;
        if at >= len || run.len == 0 {
            out.push(run);
        } else if at + run.len <= len {
            out.push(TextRun {
                color: style::muted(),
                ..run
            });
        } else {
            let head = len - at;
            out.push(TextRun {
                len: head,
                color: style::muted(),
                ..run.clone()
            });
            out.push(TextRun {
                len: run.len - head,
                ..run
            });
        }
        at += whole;
    }
    *runs = out;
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
