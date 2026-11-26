//! Compare inline objects with Emacs's `org-element` over the notes corpus.
//!
//! Needs `emacs` on PATH; `FOLIO_ORG_LISP` selects an Org checkout.
//! Skipped when Emacs or the corpus is unavailable.
use folio_doc::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Org files under `FOLIO_CORPUS` (colon-separated folders), by default
/// `~/notes:~/uni`. Hidden folders and `node_modules` are skipped.
fn corpus() -> Vec<PathBuf> {
    let roots = std::env::var("FOLIO_CORPUS").unwrap_or_else(|_| {
        let home = std::env::var("HOME").unwrap_or_default();
        format!("{home}/notes:{home}/uni")
    });
    let mut files = Vec::new();
    let mut stack: Vec<PathBuf> = roots
        .split(':')
        .filter(|r| !r.is_empty())
        .map(PathBuf::from)
        .collect();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for path in entries.flatten().map(|e| e.path()) {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "org") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn mark_type(k: &MarkKind) -> &'static str {
    match k {
        MarkKind::Bold => "bold",
        MarkKind::Italic => "italic",
        MarkKind::Underline => "underline",
        MarkKind::Strike => "strike-through",
        MarkKind::Code => "code",
        MarkKind::Verbatim => "verbatim",
        MarkKind::Link(_) | MarkKind::Url => "link",
    }
}

fn atom_type(k: &AtomKind) -> &'static str {
    match k {
        AtomKind::Timestamp(_) => "timestamp",
        AtomKind::Link(_) => "link",
        AtomKind::Math { .. } => "latex-fragment",
        AtomKind::Entity(_) => "entity",
        AtomKind::FootnoteRef(_) => "footnote-reference",
        AtomKind::Cookie(_) => "statistics-cookie",
    }
}

/// Rich text restricted to `range`, keeping marks and atoms inside it.
fn slice(r: &Rich, range: std::ops::Range<usize>, from: usize) -> Rich {
    let before = r.text[..range.start].matches(ATOM).count();
    let count = r.text[range.clone()].matches(ATOM).count();
    Rich {
        text: r.text[range.clone()].to_owned(),
        marks: r
            .marks
            .iter()
            .enumerate()
            .filter(|(n, m)| {
                m.range.start >= range.start
                    && m.range.end <= range.end
                    && (m.range != range || *n >= from)
            })
            .map(|(_, m)| m)
            .map(|m| Mark {
                range: m.range.start - range.start..m.range.end - range.start,
                kind: m.kind.clone(),
            })
            .collect(),
        atoms: r.atoms[before..before + count].to_vec(),
    }
}

fn objects(r: &Rich, out: &mut Vec<String>) {
    let mut items: Vec<(usize, usize, String)> = Vec::new();
    for (n, m) in r.marks.iter().enumerate() {
        let raw = folio_org::write_inline(&slice(r, m.range.clone(), n));
        items.push((
            m.range.start,
            n,
            format!("{}\t{}", mark_type(&m.kind), collapse(&raw)),
        ));
    }
    for ((offset, atom), n) in r.atom_offsets().zip(&r.atoms).zip(r.marks.len()..) {
        let raw = folio_org::write_inline(&Rich {
            text: ATOM.into(),
            marks: vec![],
            atoms: vec![atom.clone()],
        });
        items.push((
            offset,
            n,
            format!("{}\t{}", atom_type(&atom.kind), collapse(&raw)),
        ));
    }
    items.sort();
    out.extend(items.into_iter().map(|(_, _, s)| s));
}

/// Element names in org-element terms, in document order.
fn elements(doc: &Document, out: &mut Vec<String>) {
    for block in &doc.blocks {
        let name = match &block.kind {
            BlockKind::Heading(_) => "headline",
            BlockKind::Planning(_) => "planning",
            BlockKind::Drawer(d) if d.is_properties() => "property-drawer",
            BlockKind::Drawer(_) => "drawer",
            BlockKind::ListItem(_) => "item",
            BlockKind::Table(_) => "table",
            BlockKind::Footnote(_) => "footnote-definition",
            BlockKind::Container(c) => {
                let kind = c.kind();
                out.push(format!(
                    "ELEM\t{}",
                    match kind.as_str() {
                        "quote" => "quote-block",
                        "center" => "center-block",
                        _ => "special-block",
                    }
                ));
                elements(&c.body, out);
                continue;
            }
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
            BlockKind::Keyword(_) | BlockKind::Paragraph(_) => continue,
        };
        out.push(format!("ELEM\t{name}"));
    }
}

fn document(doc: &Document, out: &mut Vec<String>) {
    for block in &doc.blocks {
        match &block.kind {
            BlockKind::Heading(h) => objects(&h.title, out),
            BlockKind::Paragraph(p) => objects(&p.text, out),
            BlockKind::ListItem(i) => objects(&i.text, out),
            BlockKind::Footnote(f) => objects(&f.text, out),
            BlockKind::Table(t) => t.rows.iter().for_each(|r| {
                if let Row::Cells(cells) = r {
                    cells.iter().for_each(|c| objects(c, out));
                }
            }),
            BlockKind::Container(c) => document(&c.body, out),
            _ => {}
        }
    }
}

#[test]
fn inline_objects_match_org_element() {
    let files = corpus();
    if files.is_empty() {
        eprintln!("no corpus; skipping");
        return;
    }
    let out = std::env::temp_dir().join(format!("folio-objects-{}.txt", std::process::id()));
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/objects.el");
    let status = std::process::Command::new("emacs")
        .args(["-Q", "--batch", "-l"])
        .arg(&script)
        .arg(&out)
        .arg(std::env::var("FOLIO_ORG_LISP").unwrap_or_default())
        .args(&files)
        .stderr(std::process::Stdio::null())
        .status();
    if !status.is_ok_and(|s| s.success()) {
        eprintln!("emacs unavailable; skipping");
        return;
    }
    let text = std::fs::read_to_string(&out).unwrap();
    let _ = std::fs::remove_file(&out);
    let mut emacs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current = String::new();
    for line in text.lines() {
        match line.strip_prefix("FILE\t") {
            Some(f) => current = f.to_owned(),
            None => emacs
                .entry(current.clone())
                .or_default()
                .push(line.to_owned()),
        }
    }
    let (mut total, mut differing) = (0, 0);
    for path in &files {
        let key = path.display().to_string();
        let theirs = emacs.remove(&key).unwrap_or_default();
        let mut ours = Vec::new();
        let doc = folio_org::parse(&std::fs::read_to_string(path).unwrap());
        document(&doc, &mut ours);
        elements(&doc, &mut ours);
        total += theirs.len();
        if ours == theirs {
            continue;
        }
        differing += 1;
        if std::env::var_os("FOLIO_DEBUG").is_some() {
            let at = ours
                .iter()
                .zip(&theirs)
                .position(|(a, b)| a != b)
                .unwrap_or(0);
            let lo = at.saturating_sub(2);
            eprintln!("first difference at {at}");
            eprintln!("  emacs: {:#?}", &theirs[lo..(at + 3).min(theirs.len())]);
            eprintln!("  folio: {:#?}", &ours[lo..(at + 3).min(ours.len())]);
        }
        let only_emacs: Vec<_> = theirs
            .iter()
            .filter(|o| !ours.contains(o))
            .take(6)
            .collect();
        let only_ours: Vec<_> = ours
            .iter()
            .filter(|o| !theirs.contains(o))
            .take(6)
            .collect();
        eprintln!("--- {key}\n  emacs only: {only_emacs:?}\n  folio only: {only_ours:?}");
    }
    eprintln!(
        "{} files, {total} objects, {differing} files differ",
        files.len()
    );
    assert_eq!(differing, 0);
}
