//! Scanning an Org entry for active repeating timestamps and computing their stepped replacements.
use crate::Note;
use org_model::{AtomKind, Block, BlockKind, DrawerBody, MarkKind, Moment, Timestamp, Unit, When};
use org_syntax::spans::{Span, SpanKind};
use std::ops::Range;

pub(super) fn collect_entry_repeats(
    note: &Note,
    h: usize,
    end: usize,
    now: Moment,
) -> Vec<(Range<usize>, String)> {
    let mut out = Vec::new();
    let text = note.text();
    for i in h..end {
        if let Some((block, range)) = note.block(i) {
            collect_block_repeats(text, block, range, now, &mut out);
        }
    }
    out
}

pub(super) fn drawer_body_bounds(text: &str, range: Range<usize>) -> Option<(usize, usize)> {
    let slice = &text[range.clone()];
    let open_nl = slice.find('\n')?;
    let close_nl = slice.rfind('\n')?;
    Some((range.start + open_nl + 1, range.start + close_nl + 1))
}

pub(super) fn has_active_repeater(raw: &str) -> bool {
    let mut at = 0;
    while at < raw.len() {
        let Some(rel) = raw[at..].find('<') else {
            break;
        };
        let start = at + rel;
        let Some(close) = raw[start..].find('>') else {
            break;
        };
        let end = start + close + 1;
        if let Some((t, len)) = org_syntax::parse_timestamp(&raw[start..end])
            && len == end - start
            && t.active
            && t.repeater.is_some()
        {
            return true;
        }
        at = start + 1;
    }
    false
}

fn collect_block_repeats(
    text: &str,
    block: &Block,
    range: Range<usize>,
    now: Moment,
    out: &mut Vec<(Range<usize>, String)>,
) {
    match &block.kind {
        BlockKind::Heading(head) => {
            let line = text[range.clone()].split('\n').next().unwrap_or("");
            let parts = crate::deco::parts(line, head);
            let title = range.start + parts.title.start..range.start + parts.title.end;
            let spans = org_syntax::spans::spans(&text[title.clone()]);
            collect_from_spans(text, title.start, &spans, now, out);
        }
        BlockKind::Planning(p) => {
            for it in &p.items {
                if it.stamp.active {
                    let r = range.start + it.date.start..range.start + it.date.end;
                    collect_in_range_span(text, r, now, out);
                }
            }
        }
        BlockKind::Drawer(d) => {
            let Some((body_start, close_start)) = drawer_body_bounds(text, range) else {
                return;
            };
            match &d.body {
                DrawerBody::Properties(_) => {
                    collect_raw_timestamps(text, body_start..close_start, now, out);
                }
                DrawerBody::Lines(_) => {
                    collect_drawer_repeats(text, body_start..close_start, now, out);
                }
            }
        }
        BlockKind::Paragraph(_) | BlockKind::ListItem(_) | BlockKind::Footnote(_) => {
            let spans = org_syntax::spans::spans(&text[range.clone()]);
            collect_from_spans(text, range.start, &spans, now, out);
        }
        BlockKind::Table(_) => collect_table_repeats(text, range, now, out),
        BlockKind::Verbatim(v) if v.kind() == "verse" => {
            if let Some((body_start, close_start)) = drawer_body_bounds(text, range) {
                let spans = org_syntax::spans::spans(&text[body_start..close_start]);
                collect_from_spans(text, body_start, &spans, now, out);
            }
        }
        _ => {}
    }
}

fn collect_drawer_repeats(
    text: &str,
    body_range: Range<usize>,
    now: Moment,
    out: &mut Vec<(Range<usize>, String)>,
) {
    let sub = org_syntax::parse(&text[body_range.clone()]);
    let mut at = body_range.start + sub.leading.len();
    for b in &sub.blocks {
        let end = (at + b.source.len()).min(body_range.end);
        let lines_end = if text[..end].ends_with('\n') {
            end - 1
        } else {
            end
        };
        collect_block_repeats(text, b, at..lines_end, now, out);
        at = end + b.trailing.len();
    }
}

fn collect_table_repeats(
    text: &str,
    range: Range<usize>,
    now: Moment,
    out: &mut Vec<(Range<usize>, String)>,
) {
    let mut at = range.start;
    for line in text[range.clone()].split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let trimmed = body.trim_start_matches([' ', '\t']);
        if trimmed.starts_with('|') && !trimmed.starts_with("|-") {
            let offset = at + (body.len() - trimmed.len());
            let mut pos = offset + 1;
            for cell in trimmed[1..].split('|') {
                let spans = org_syntax::spans::cell_spans(cell);
                collect_from_spans(text, pos, &spans, now, out);
                pos += cell.len() + 1;
            }
        }
        at += line.len();
    }
}

fn collect_from_spans(
    text: &str,
    base: usize,
    spans: &[Span],
    now: Moment,
    out: &mut Vec<(Range<usize>, String)>,
) {
    for sp in spans {
        match &sp.kind {
            SpanKind::Atom(AtomKind::Timestamp(t)) if t.active => {
                collect_in_range_span(text, base + sp.range.start..base + sp.range.end, now, out);
            }
            SpanKind::Mark { kind, children, .. } if !matches!(kind, MarkKind::Link(_)) => {
                collect_from_spans(text, base, children, now, out);
            }
            _ => {}
        }
    }
}

fn collect_in_range_span(
    text: &str,
    range: Range<usize>,
    now: Moment,
    out: &mut Vec<(Range<usize>, String)>,
) {
    let slice = &text[range.clone()];
    if !slice.starts_with('<') {
        return;
    }
    let Some(close) = slice.find('>') else {
        return;
    };
    let first_end = range.start + close + 1;
    if let Some(rep) = step_single_active(&text[range.start..first_end], now) {
        out.push((range.start..first_end, rep));
    }
    if text[first_end..range.end].starts_with("--<") {
        let second_start = first_end + 2;
        if let Some(rep) = step_single_active(&text[second_start..range.end], now) {
            out.push((second_start..range.end, rep));
        }
    }
}

fn collect_raw_timestamps(
    text: &str,
    range: Range<usize>,
    now: Moment,
    out: &mut Vec<(Range<usize>, String)>,
) {
    let mut at = range.start;
    while at < range.end {
        let Some(rel) = text[at..range.end].find('<') else {
            break;
        };
        let start = at + rel;
        if let Some((t, len)) = org_syntax::parse_timestamp(&text[start..range.end])
            && t.active
        {
            collect_in_range_span(text, start..start + len, now, out);
            at = start + len;
        } else {
            at = start + 1;
        }
    }
}

fn step_single_active(raw: &str, now: Moment) -> Option<String> {
    let (stamp, len) = org_syntax::parse_timestamp(raw)?;
    if len != raw.len() || !stamp.active {
        return None;
    }
    let When::At(m) = stamp.when else {
        return None;
    };
    let repeater = stamp.repeater?;
    if repeater.value == 0 {
        return None;
    }
    let next_m = m.repeat(repeater, now)?;
    let base = org_syntax::write_timestamp(&Timestamp {
        active: true,
        when: When::At(next_m),
        repeater: None,
        warning: None,
    });
    let mut out = base[..base.len() - 1].to_owned();
    let inner = &raw[1..raw.len() - 1];
    for (i, tok) in inner[10..].split_whitespace().enumerate() {
        if i == 0 && !tok.contains(|c: char| c.is_ascii_digit()) {
            continue;
        }
        if is_time_token(tok) || is_temp_delay(tok) {
            continue;
        }
        out.push(' ');
        out.push_str(tok);
    }
    out.push('>');
    Some(out)
}

fn is_time_token(tok: &str) -> bool {
    let clock = |s: &str| {
        let Some((h, m)) = s.split_once(':') else {
            return false;
        };
        !h.is_empty()
            && h.len() <= 2
            && m.len() == 2
            && h.bytes().all(|b| b.is_ascii_digit())
            && m.bytes().all(|b| b.is_ascii_digit())
    };
    match tok.split_once('-') {
        Some((a, b)) => clock(a) && clock(b),
        None => clock(tok),
    }
}

fn is_temp_delay(tok: &str) -> bool {
    let Some(rest) = tok.strip_prefix("--") else {
        return false;
    };
    let Some(unit) = rest.chars().last() else {
        return false;
    };
    Unit::from_char(unit).is_some()
        && rest.len() > 1
        && rest[..rest.len() - 1].bytes().all(|b| b.is_ascii_digit())
}
