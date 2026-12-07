//! Note titles (`#+title:` with filename fallback), filename validation, and title/filename syncing.
use org_model::{BlockKind, Document};
use std::ops::Range;
use std::path::{Path, PathBuf};

const RESERVED_WIN_NAMES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// The explicit `#+title:` of `doc` (all `#+title:` lines joined with a space), or `None` if absent/empty.
pub fn explicit_title(doc: &Document) -> Option<String> {
    let titles: Vec<String> = doc
        .blocks
        .iter()
        .filter_map(|b| match &b.kind {
            BlockKind::Title(t) => Some(plain(&t.text)),
            _ => None,
        })
        .filter(|t| !t.is_empty())
        .collect();
    let joined = titles.join(" ");
    (!joined.is_empty()).then_some(joined)
}

/// Parse `src` and return its explicit `#+title:`, if present.
pub fn explicit_title_in(src: &str) -> Option<String> {
    explicit_title(&org_syntax::parse(src))
}

/// Note title: its explicit `#+title:`, else the file's stem.
pub fn title(doc: &Document, path: &Path) -> String {
    explicit_title(doc).unwrap_or_else(|| stem(path))
}

/// The file name of `path` without its extension, or empty if it has none.
pub fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub(crate) fn plain(r: &org_model::Rich) -> String {
    r.text.replace(org_model::ATOM, "").trim().to_owned()
}

/// Default content of a newly created note with `title`.
pub fn new_note_content(title: &str) -> String {
    format!("#+title: {title}\n\n")
}

/// Errors if `name` is not a valid file or folder name on Windows, macOS, or Linux.
pub fn check_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    let stem = name.split('.').next().unwrap_or("").to_ascii_lowercase();
    if name.is_empty() || name == "." || name == ".." {
        Err("A name cannot be empty.".into())
    } else if let Some(c) = name
        .chars()
        .find(|c| r#"/\:*?"<>|"#.contains(*c) || c.is_control())
    {
        Err(format!("A name cannot hold {c:?}."))
    } else if name.ends_with('.') {
        Err("A name cannot end with a dot.".into())
    } else if RESERVED_WIN_NAMES.contains(&stem.as_str()) {
        Err(format!("Windows keeps the name {name:?} for itself."))
    } else {
        Ok(name)
    }
}

/// Turn an arbitrary title into a portable filename stem, or `None` if nothing usable remains.
pub fn sanitize_filename(title: &str) -> Option<String> {
    let mut clean = String::with_capacity(title.len());
    let mut space = false;
    for c in title.chars() {
        if r#"/\:*?"<>|"#.contains(c) || c.is_control() || c.is_whitespace() {
            if !clean.is_empty() {
                space = true;
            }
        } else {
            if space {
                clean.push(' ');
                space = false;
            }
            clean.push(c);
        }
    }
    let clean = clean.trim().trim_end_matches('.').trim();
    if clean.is_empty() || clean == "." || clean == ".." {
        return None;
    }
    let stem = clean.split('.').next().unwrap_or("").to_ascii_lowercase();
    if RESERVED_WIN_NAMES.contains(&stem.as_str()) {
        return Some(format!("{clean}_"));
    }
    Some(clean.to_owned())
}

/// Whether a file's stem matches `title` (verbatim or via [`sanitize_filename`], case-insensitively).
pub fn stem_matches_title(stem: &str, title: &str) -> bool {
    let (stem, title) = (stem.trim(), title.trim());
    if stem.is_empty() || title.is_empty() {
        return false;
    }
    stem.eq_ignore_ascii_case(title)
        || sanitize_filename(title).is_some_and(|s| stem.eq_ignore_ascii_case(&s))
}

/// The path after renaming `path` to `name`. Notes get `.org` added if missing.
pub fn renamed_path(path: &Path, name: &str, note: bool) -> Result<PathBuf, String> {
    let name = check_name(name)?;
    let org = name.to_ascii_lowercase().ends_with(".org");
    let name = if note && !org {
        format!("{name}.org")
    } else {
        name.to_owned()
    };
    Ok(path.with_file_name(name))
}

/// Byte-range edits to set `src`'s `#+title:` to `new_title` without touching unrelated lines.
pub fn set_title_edits(src: &str, new_title: &str) -> Vec<(Range<usize>, String)> {
    let new_title = new_title.trim();
    if new_title.is_empty() || new_title.contains(['\n', '\r']) {
        return Vec::new();
    }
    let doc = org_syntax::parse(src);
    let mut edits = Vec::new();
    let mut pos = doc.leading.len();
    let mut seen_title = false;
    let mut insert_at = doc.leading.len();
    let mut need_leading_nl = false;
    for (i, block) in doc.blocks.iter().enumerate() {
        let start = pos;
        let source_end = start + block.source.len();
        pos = source_end + block.trailing.len();
        if i == 0
            && let BlockKind::Drawer(d) = &block.kind
            && d.is_properties()
        {
            insert_at = source_end;
            need_leading_nl = !block.source.ends_with('\n');
        }
        if let BlockKind::Title(t) = &block.kind {
            if !seen_title {
                seen_title = true;
                let line_len = block.source.trim_end_matches(['\r', '\n']).len();
                let prefix = t.indent.len() + 2 + t.key.len() + 1;
                let (from, rep) = if t.gap.is_empty() {
                    (start + prefix, format!(" {new_title}"))
                } else {
                    (start + prefix + t.gap.len(), new_title.to_owned())
                };
                if src[from..start + line_len] != rep {
                    edits.push((from..start + line_len, rep));
                }
            } else {
                edits.push((start..source_end, String::new()));
            }
        }
    }
    if !seen_title {
        let lead = if need_leading_nl { "\n" } else { "" };
        edits.push((
            insert_at..insert_at,
            format!("{lead}#+title: {new_title}\n"),
        ));
    }
    edits
}

/// Apply sorted, non-overlapping byte-range `edits` to `src`.
pub fn apply_edits(src: &str, edits: &[(Range<usize>, String)]) -> String {
    if edits.is_empty() {
        return src.to_owned();
    }
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0;
    for (range, rep) in edits {
        out.push_str(&src[cursor..range.start]);
        out.push_str(rep);
        cursor = range.end;
    }
    out.push_str(&src[cursor..]);
    out
}
