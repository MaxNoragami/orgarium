//! What we read in a document, printed as `element.el` prints what Emacs's `org-element` reads.
use org_model::{AtomKind, Block, BlockKind, LiteralKind, MarkKind};
use org_syntax::spans::{Opaque, Span, SpanKind};
use std::ops::Range;

/// Whitespace runs as one space, trimmed, and U+200B made visible, as `element-show` does.
fn show(s: &str) -> String {
    let mut out = String::new();
    for (n, part) in s
        .split([' ', '\t', '\n'])
        .filter(|p| !p.is_empty())
        .enumerate()
    {
        if n > 0 {
            out.push(' ');
        }
        out.push_str(part);
    }
    out.trim_matches([' ', '\t', '\n', '\r'])
        .replace('\u{200b}', "<ZWSP>")
}

fn type_name(kind: &SpanKind) -> &'static str {
    match kind {
        SpanKind::Mark { kind, .. } => match kind {
            MarkKind::Bold => "bold",
            MarkKind::Italic => "italic",
            MarkKind::Underline => "underline",
            MarkKind::Strike => "strike-through",
            MarkKind::Code => "code",
            MarkKind::Verbatim => "verbatim",
            MarkKind::Link(_) | MarkKind::Url => "link",
            MarkKind::Footnote(_) => "footnote-reference",
        },
        SpanKind::Opaque(o) => match o {
            Opaque::ExportSnippet => "export-snippet",
            Opaque::Macro => "macro",
            Opaque::BabelCall => "inline-babel-call",
            Opaque::InlineSource => "inline-src-block",
        },
        SpanKind::Atom(a) => match a {
            AtomKind::Timestamp(_) => "timestamp",
            AtomKind::Link(_) => "link",
            AtomKind::Math { .. } => "latex-fragment",
            AtomKind::Entity(_) => "entity",
            AtomKind::FootnoteRef(_) => "footnote-reference",
            AtomKind::Cookie(_) => "statistics-cookie",
        },
    }
}

/// Objects of `s` within `range`, and plain text with U+200B when `text`, in `org-element-map` order.
fn objects(s: &str, spans: &[Span], range: Range<usize>, text: bool, out: &mut Vec<String>) {
    let mut at = range.start;
    let plain = |from: usize, to: usize, out: &mut Vec<String>| {
        if text && s[from..to].contains('\u{200b}') {
            out.push(format!("TEXT\t{}", show(&s[from..to])));
        }
    };
    for sp in spans {
        plain(at, sp.range.start, out);
        out.push(format!(
            "{}\t{}",
            type_name(&sp.kind),
            show(&s[sp.range.clone()])
        ));
        if let SpanKind::Mark {
            kind,
            inner,
            children,
        } = &sp.kind
            && !kind.literal()
        {
            objects(s, children, inner.clone(), text, out);
        }
        at = sp.range.end;
    }
    plain(at, range.end, out);
}

/// Objects in `s[range]`, found as the page finds them.
fn objects_in(s: &str, range: Range<usize>, text: bool, out: &mut Vec<String>) {
    let part = &s[range];
    objects(
        part,
        &org_syntax::spans::spans(part),
        0..part.len(),
        text,
        out,
    );
}

/// The element `block` is, in `org-element` terms, or `None` for one Emacs reads as no element we print.
fn element(block: &Block) -> Option<&'static str> {
    Some(match &block.kind {
        BlockKind::Heading(_) => "headline",
        BlockKind::Planning(_) => "planning",
        BlockKind::Drawer(d) if d.is_properties() => "property-drawer",
        BlockKind::Drawer(_) => "drawer",
        BlockKind::ListItem(_) => "item",
        BlockKind::Table(_) => "table",
        BlockKind::Footnote(_) => "footnote-definition",
        BlockKind::Begin(f) => match f.kind().as_str() {
            "quote" => "quote-block",
            "center" => "center-block",
            _ => "special-block",
        },
        BlockKind::Verbatim(v) => match v.kind().as_str() {
            "src" => "src-block",
            "example" => "example-block",
            "export" => "export-block",
            "comment" => "comment-block",
            _ => "verse-block",
        },
        BlockKind::Literal(l) => match l.kind {
            LiteralKind::LatexEnv => "latex-environment",
            LiteralKind::FixedWidth => "fixed-width",
            LiteralKind::Comment => "comment",
            LiteralKind::Rule => "horizontal-rule",
            LiteralKind::Clock => "clock",
            LiteralKind::Diary => "diary-sexp",
            LiteralKind::Dynamic => "dynamic-block",
            LiteralKind::Unknown => "unknown",
        },
        BlockKind::End(_) | BlockKind::Keyword(_) | BlockKind::Title(_) => return None,
        BlockKind::Paragraph(_) => return None,
    })
}

/// Lines for one block: its element, then its objects.
fn block(b: &Block, out: &mut Vec<String>) {
    let src = b.source.as_str();
    match &b.kind {
        BlockKind::Heading(h) => {
            let line = src.split('\n').next().unwrap_or_default();
            let line = line.strip_suffix('\r').unwrap_or(line);
            let parts =
                org_syntax::heading_parts(line, h.level, |w| h.keyword.as_deref() == Some(w));
            out.push(format!(
                "headline\t{}\t{}\t{}\t{}",
                h.keyword.as_deref().unwrap_or("-"),
                h.priority.map_or("-".into(), |p| p.to_string()),
                &line[parts.title.clone()],
                h.tags.join(":")
            ));
            objects_in(line, parts.title, false, out);
        }
        BlockKind::Paragraph(_) => objects_in(src, 0..src.len(), true, out),
        BlockKind::ListItem(item) => {
            out.push("item".into());
            let start = (item.indent.len() + item.marker.len()).min(src.len());
            let (tag, text) = item_tag(src, start);
            if let Some(tag) = tag {
                objects_in(src, tag, false, out);
            }
            objects_in(src, text..src.len(), true, out);
        }
        BlockKind::Footnote(f) => {
            out.push("footnote-definition".into());
            let start = format!("[fn:{}]{}", f.label, f.gap).len();
            objects_in(src, start.min(src.len())..src.len(), true, out);
        }
        BlockKind::Table(_) => {
            out.push("table".into());
            for line in src.lines() {
                table_row(line, out);
            }
        }
        _ => out.extend(element(b).map(str::to_owned)),
    }
}

/// The tag of a description item whose text starts at `start`, as `term :: `, and where the rest starts.
fn item_tag(src: &str, start: usize) -> (Option<Range<usize>>, usize) {
    let line_end = src[start..].find('\n').map_or(src.len(), |n| start + n);
    let line = &src[start..line_end];
    let found = line.rmatch_indices("::").find(|(at, _)| {
        let after = &line[at + 2..];
        *at > 0
            && line[..*at].ends_with([' ', '\t'])
            && (after.is_empty() || after.starts_with([' ', '\t']))
    });
    let Some((at, _)) = found else {
        return (None, start);
    };
    let tag_end = start + line[..at].trim_end_matches([' ', '\t']).len();
    let rest = start + at + 2;
    let text = rest
        + (src[rest..line_end].len() - src[rest..line_end].trim_start_matches([' ', '\t']).len());
    (Some(start..tag_end), text)
}

/// Objects in each cell of a table line; a rule or a formula line has none.
fn table_row(line: &str, out: &mut Vec<String>) {
    let row = line.trim_start();
    if !row.starts_with('|') || row.starts_with("|-") {
        return;
    }
    let mut cells: Vec<&str> = row[1..].split('|').collect();
    if row.len() > 1 && row.ends_with('|') {
        cells.pop();
    }
    for cell in cells {
        let spans: Vec<_> = org_syntax::spans::cell_spans(cell)
            .into_iter()
            .filter(|span| !matches!(span.kind, SpanKind::Atom(AtomKind::Cookie(_))))
            .collect();
        objects(cell, &spans, 0..cell.len(), false, out);
    }
}

/// What `element.el` prints for `src`, from our parse.
pub fn ours(src: &str) -> String {
    let mut out = Vec::new();
    for b in &org_syntax::parse(src).blocks {
        block(b, &mut out);
    }
    out.iter().map(|l| format!("{l}\n")).collect()
}
