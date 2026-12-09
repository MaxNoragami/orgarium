use crate::{normalize, relative};
use org_model::{AtomKind, BlockKind, MarkKind};
use org_syntax::spans::{Span, SpanKind, cell_spans, spans};
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

pub fn remap_path(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    let rest = path.strip_prefix(from).ok()?;
    Some(if rest.as_os_str().is_empty() {
        to.to_path_buf()
    } else {
        to.join(rest)
    })
}

#[derive(Clone, Copy, Debug)]
pub enum PathChange<'a> {
    Moved { from: &'a Path, to: &'a Path },
    Removed(&'a Path),
}

impl PathChange<'_> {
    pub fn apply(self, path: &Path) -> Option<PathBuf> {
        match self {
            PathChange::Moved { from, to } => {
                Some(remap_path(path, from, to).unwrap_or_else(|| path.to_path_buf()))
            }
            PathChange::Removed(gone) => (!path.starts_with(gone)).then(|| path.to_path_buf()),
        }
    }

    pub fn follow(self, path: &mut PathBuf) -> bool {
        self.apply(path).map(|next| *path = next).is_some()
    }
}

pub fn file_target(path: &Path, home: Option<&Path>) -> String {
    let body = match home.and_then(|h| path.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", slash_path(rest)),
        None => slash_path(path),
    };
    format!("file:{body}")
}

pub fn rewrite_links_edits(
    src: &str,
    old_note: &Path,
    from: &Path,
    to: &Path,
    home: Option<&Path>,
) -> Vec<(Range<usize>, String)> {
    let new_note = remap_path(old_note, from, to).unwrap_or_else(|| old_note.to_path_buf());
    let ctx = Ctx {
        old_note,
        new_note: &new_note,
        from,
        to,
        home,
    };
    let doc = org_syntax::parse(src);
    let mut edits = Vec::new();
    let mut pos = doc.leading.len();
    for block in &doc.blocks {
        let start = pos;
        pos += block.source.len() + block.trailing.len();
        collect_block(&block.kind, start, &block.source, src, &ctx, &mut edits);
    }
    edits
}

struct Ctx<'a> {
    old_note: &'a Path,
    new_note: &'a Path,
    from: &'a Path,
    to: &'a Path,
    home: Option<&'a Path>,
}

fn collect_block(
    kind: &BlockKind,
    start: usize,
    source: &str,
    full: &str,
    ctx: &Ctx,
    out: &mut Vec<(Range<usize>, String)>,
) {
    let slice_from = match kind {
        BlockKind::Paragraph(_) | BlockKind::Footnote(_) => Some(0),
        BlockKind::ListItem(item) => Some(item.indent.len() + item.marker.len()),
        BlockKind::Title(t) => Some(t.indent.len() + 2 + t.key.len() + 1 + t.gap.len()),
        BlockKind::Keyword(k) => Some(k.indent.len() + 2 + k.key.len() + 1 + k.gap.len()),
        BlockKind::Heading(_) => {
            let line = source.split('\n').next().unwrap_or("");
            let skip = line.bytes().take_while(|&b| b == b'*').count();
            let text = &line[skip..];
            scan_region(start + skip, text, full, false, ctx, out);
            return;
        }
        BlockKind::Table(_) => {
            scan_table(start, source, full, ctx, out);
            return;
        }
        _ => None,
    };
    if let Some(skip) = slice_from
        && skip < source.len()
    {
        scan_region(start + skip, &source[skip..], full, false, ctx, out);
    }
}

fn scan_table(
    start: usize,
    source: &str,
    full: &str,
    ctx: &Ctx,
    out: &mut Vec<(Range<usize>, String)>,
) {
    let mut line_at = start;
    for line in source.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let trimmed = body.trim_start();
        if trimmed.starts_with('|') && !trimmed.starts_with("|-") {
            let mut offset = body.len() - trimmed.len() + 1;
            for cell in trimmed[1..].split('|') {
                scan_region(line_at + offset, cell, full, true, ctx, out);
                offset += cell.len() + 1;
            }
        }
        line_at += line.len();
    }
}

fn scan_region(
    base: usize,
    text: &str,
    full: &str,
    in_cell: bool,
    ctx: &Ctx,
    out: &mut Vec<(Range<usize>, String)>,
) {
    if !text.contains(':') && !text.contains("[[") && !text.contains(".org") {
        return;
    }
    let found = if in_cell {
        cell_spans(text)
    } else {
        spans(text)
    };
    visit_spans(&found, base, text, full, ctx, out);
}

fn visit_spans(
    list: &[Span],
    base: usize,
    text: &str,
    full: &str,
    ctx: &Ctx,
    out: &mut Vec<(Range<usize>, String)>,
) {
    for sp in list {
        let range = base + sp.range.start..base + sp.range.end;
        match &sp.kind {
            SpanKind::Atom(AtomKind::Link(target)) => {
                if let Some(rep) = rewrite_target(target, ctx) {
                    out.push((range, format!("[[{}]]", org_syntax::escape_link(&rep))));
                }
            }
            SpanKind::Mark {
                kind: MarkKind::Link(target),
                inner,
                ..
            } => {
                if let Some(rep) = rewrite_target(target, ctx) {
                    let label = &full[base + inner.start..base + inner.end];
                    out.push((
                        range,
                        format!("[[{}][{label}]]", org_syntax::escape_link(&rep)),
                    ));
                }
            }
            SpanKind::Mark {
                kind: MarkKind::Url,
                ..
            } => {
                let raw = &text[sp.range.clone()];
                if let Some(rep) = rewrite_target(raw, ctx) {
                    let plain = matches!(
                        spans(&rep).as_slice(),
                        [Span { range: r, kind: SpanKind::Mark { kind: MarkKind::Url, .. } }]
                            if *r == (0..rep.len())
                    );
                    let formatted = if plain {
                        rep
                    } else {
                        format!("[[{}]]", org_syntax::escape_link(&rep))
                    };
                    out.push((range, formatted));
                }
            }
            SpanKind::Mark { children, .. } => visit_spans(children, base, text, full, ctx, out),
            SpanKind::Atom(_) | SpanKind::Opaque(_) => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Home,
    Absolute,
    Relative,
}

fn rewrite_target(target: &str, ctx: &Ctx) -> Option<String> {
    let (had_prefix, rest) = if let Some(r) = target.strip_prefix("file:") {
        (true, r)
    } else {
        let (file, _) = split_suffix(target);
        (!file.contains(':') && file.ends_with(".org")).then_some((false, target))?
    };
    let (file_part, suffix) = split_suffix(rest);
    if file_part.is_empty() {
        return None;
    }
    let (style, old_resolved) = resolve_file(file_part, ctx.old_note, ctx.home);
    let moved_target = remap_path(&old_resolved, ctx.from, ctx.to);
    let dir_changed = ctx.new_note.parent() != ctx.old_note.parent();
    if moved_target.is_none() && !(style == Style::Relative && dir_changed) {
        return None;
    }
    let final_target = moved_target.unwrap_or(old_resolved);
    let new_file = format_file(style, &final_target, ctx.new_note, ctx.home);
    let prefix = if had_prefix { "file:" } else { "" };
    let new_raw = match suffix {
        Some(s) => format!("{prefix}{new_file}::{s}"),
        None => format!("{prefix}{new_file}"),
    };
    (new_raw != target).then_some(new_raw)
}

fn split_suffix(s: &str) -> (&str, Option<&str>) {
    match s.split_once("::") {
        Some((file, suffix)) => (file, Some(suffix)),
        None => (s, None),
    }
}

fn resolve_file(file_part: &str, old_note: &Path, home: Option<&Path>) -> (Style, PathBuf) {
    if let Some(rest) = file_part.strip_prefix("~/") {
        let expanded = match home {
            Some(h) => h.join(rest),
            None => PathBuf::from(file_part),
        };
        return (Style::Home, normalize(&expanded));
    }
    let path = Path::new(file_part);
    if path.is_absolute() {
        return (Style::Absolute, normalize(path));
    }
    let base = old_note.parent().unwrap_or(Path::new("."));
    (Style::Relative, normalize(&base.join(path)))
}

fn format_file(style: Style, target: &Path, new_note: &Path, home: Option<&Path>) -> String {
    match style {
        Style::Home => {
            if let Some(h) = home
                && let Ok(rest) = target.strip_prefix(h)
            {
                return format!("~/{}", slash_path(rest));
            }
            let base = new_note.parent().unwrap_or(Path::new("."));
            slash_path(&relative(target, base))
        }
        Style::Absolute => slash_path(target),
        Style::Relative => {
            let base = new_note.parent().unwrap_or(Path::new("."));
            slash_path(&relative(target, base))
        }
    }
}

pub(crate) fn slash_path(path: &Path) -> String {
    let mut parts = Vec::new();
    let mut has_prefix = false;
    let mut rooted = false;
    for c in path.components() {
        match c {
            Component::Prefix(p) => {
                has_prefix = true;
                parts.push(p.as_os_str().to_string_lossy().into_owned());
            }
            Component::RootDir => rooted = true,
            Component::CurDir => {}
            Component::ParentDir => parts.push("..".to_owned()),
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
        }
    }
    let joined = parts.join("/");
    if rooted && !has_prefix {
        format!("/{joined}")
    } else if rooted && has_prefix && parts.len() == 1 {
        format!("{joined}/")
    } else {
        joined
    }
}
