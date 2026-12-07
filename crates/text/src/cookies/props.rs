//! `:COOKIE_DATA:` property lookup and heading-hierarchy helpers for statistics cookies.
use org_model::{BlockKind, Document, DrawerBody, LiteralKind};

pub(super) fn heading_level(doc: &Document, h: usize) -> Option<usize> {
    match &doc.blocks.get(h)?.kind {
        BlockKind::Heading(head) => Some(head.level),
        _ => None,
    }
}

pub(super) fn parent_heading(doc: &Document, h: usize) -> Option<usize> {
    let level = heading_level(doc, h)?;
    if level <= 1 {
        return None;
    }
    (0..h)
        .rev()
        .find(|&i| heading_level(doc, i).is_some_and(|l| l < level))
}

/// Whether `haystack` contains `needle` as a whole word (alphanumeric boundaries, matching Org's
/// `\<word\>`).
pub(super) fn has_word(haystack: &str, needle: &str, case_sensitive: bool) -> bool {
    haystack
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| match case_sensitive {
            true => w == needle,
            false => w.eq_ignore_ascii_case(needle),
        })
}

/// Local (non-inherited) `:COOKIE_DATA:` of heading `h`, or the file-level `:PROPERTIES:` drawer
/// when `h` is `None`.
pub(super) fn local_cookie_data(doc: &Document, h: Option<usize>) -> Option<String> {
    let idx = entry_property_drawer(doc, h)?;
    let (base, plus) = drawer_cookie_data(doc, idx);
    combine_prop(base, &plus)
}

/// Inherited `:COOKIE_DATA:` starting at heading `h`, plus the heading block index that provided
/// the base property (`None` if provided at file level).
pub(super) fn inherited_cookie_data(doc: &Document, h: usize) -> Option<(String, Option<usize>)> {
    let mut suffixes: Vec<Vec<String>> = Vec::new();
    let mut cur = Some(h);
    while let Some(anc) = cur {
        if let Some(idx) = entry_property_drawer(doc, Some(anc)) {
            let (base, plus) = drawer_cookie_data(doc, idx);
            if let Some(b) = base {
                return Some((append_suffixes(b, &suffixes), Some(anc)));
            }
            if !plus.is_empty() {
                suffixes.push(plus);
            }
        }
        cur = parent_heading(doc, anc);
    }
    if let Some(idx) = entry_property_drawer(doc, None) {
        let (base, plus) = drawer_cookie_data(doc, idx);
        if let Some(b) = base {
            return Some((append_suffixes(b, &suffixes), None));
        }
        if !plus.is_empty() {
            suffixes.push(plus);
        }
    }
    if let Some(kw) = file_keyword_cookie_data(doc) {
        return Some((append_suffixes(kw, &suffixes), None));
    }
    let flat: Vec<String> = suffixes.into_iter().rev().flatten().collect();
    combine_prop(None, &flat).map(|v| (v, None))
}

fn entry_property_drawer(doc: &Document, h: Option<usize>) -> Option<usize> {
    match h {
        Some(h) => {
            let after = if h + 1 < doc.blocks.len()
                && matches!(doc.blocks[h + 1].kind, BlockKind::Planning(_))
            {
                h + 1
            } else {
                h
            };
            if !doc.blocks[after].trailing.is_empty() || after + 1 >= doc.blocks.len() {
                return None;
            }
            matches!(&doc.blocks[after + 1].kind, BlockKind::Drawer(d) if d.is_properties())
                .then_some(after + 1)
        }
        None => {
            for (i, b) in doc.blocks.iter().enumerate() {
                match &b.kind {
                    BlockKind::Literal(l) if l.kind == LiteralKind::Comment => continue,
                    BlockKind::Drawer(d) if d.is_properties() => return Some(i),
                    _ => break,
                }
            }
            None
        }
    }
}

fn drawer_cookie_data(doc: &Document, idx: usize) -> (Option<String>, Vec<String>) {
    let Some(BlockKind::Drawer(d)) = doc.blocks.get(idx).map(|b| &b.kind) else {
        return (None, Vec::new());
    };
    let DrawerBody::Properties(props) = &d.body else {
        return (None, Vec::new());
    };
    let mut base: Option<String> = None;
    let mut plus = Vec::new();
    for p in props {
        let v = p.value.trim();
        if p.key.eq_ignore_ascii_case("cookie_data") {
            if base.is_none() {
                base = Some(v.to_owned());
            }
        } else if p.key.eq_ignore_ascii_case("cookie_data+") {
            if let Some(b) = &mut base {
                *b = join_prop(Some(b), v);
            } else {
                plus.push(v.to_owned());
            }
        }
    }
    (base, plus)
}

fn file_keyword_cookie_data(doc: &Document) -> Option<String> {
    let mut val: Option<String> = None;
    for b in &doc.blocks {
        let BlockKind::Keyword(k) = &b.kind else {
            continue;
        };
        if !k.key.eq_ignore_ascii_case("property") {
            continue;
        }
        let trimmed = k.value.text.trim();
        let (name, rest) = match trimmed.split_once(char::is_whitespace) {
            Some((n, r)) => (n, r.trim()),
            None => (trimmed, ""),
        };
        if name.eq_ignore_ascii_case("cookie_data") {
            val = Some(rest.to_owned());
        } else if name.eq_ignore_ascii_case("cookie_data+") {
            val = Some(join_prop(val.as_deref(), rest));
        }
    }
    val
}

fn join_prop(base: Option<&str>, add: &str) -> String {
    match (base.filter(|s| !s.is_empty()), add.is_empty()) {
        (Some(b), false) => format!("{b} {add}"),
        (Some(b), true) => b.to_owned(),
        (None, _) => add.to_owned(),
    }
}

fn combine_prop(base: Option<String>, plus: &[String]) -> Option<String> {
    if base.is_none() && plus.is_empty() {
        return None;
    }
    let mut acc = base.unwrap_or_default();
    for p in plus {
        acc = join_prop(Some(&acc), p);
    }
    Some(acc)
}

fn append_suffixes(mut base: String, suffixes: &[Vec<String>]) -> String {
    for group in suffixes.iter().rev() {
        for p in group {
            base = join_prop(Some(&base), p);
        }
    }
    base
}
