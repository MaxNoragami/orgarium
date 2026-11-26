//! Round-trip checks over a real notes directory.
//!
//! Reads `FOLIO_CORPUS` (default `~/notes`) read-only. Skips when absent.
use folio_doc::{Block, BlockKind, Document};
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

fn kind_name(b: &Block) -> String {
    match &b.kind {
        BlockKind::Literal(l) => format!("Literal::{:?}", l.kind),
        k => format!("{k:?}").split('(').next().unwrap_or("").to_owned(),
    }
}

fn canonical(block: &Block) -> String {
    let mut b = block.clone();
    b.forget_source();
    b.trailing.clear();
    folio_org::write(&Document {
        leading: String::new(),
        blocks: vec![b],
        final_newline: true,
    })
}

fn structure(doc: &Document) -> Document {
    let mut d = doc.clone();
    d.forget_sources();
    d
}

#[test]
fn corpus_round_trips() {
    let files = corpus();
    if files.is_empty() {
        eprintln!("no corpus; skipping");
        return;
    }
    let mut exact_failures = Vec::new();
    let mut canonical_failures = Vec::new();
    let mut reparse_failures = Vec::new();
    let mut realigned = Vec::new();
    let mut blocks = 0;
    for path in &files {
        let src = std::fs::read_to_string(path).unwrap();
        let doc = folio_org::parse(&src);
        if folio_org::write(&doc) != src {
            exact_failures.push(path.display().to_string());
        }
        for block in &doc.blocks {
            blocks += 1;
            let source = block.source.as_deref().unwrap_or_default();
            let written = canonical(block);
            if written == source {
                continue;
            }
            // Edited tables are realigned like org-table-align; those are
            // checked against Emacs below.
            if matches!(block.kind, BlockKind::Table(_)) {
                realigned.push((source.to_owned(), written));
            } else {
                canonical_failures.push((
                    path.clone(),
                    kind_name(block),
                    source.to_owned(),
                    written,
                ));
            }
        }
        let mut forgotten = doc.clone();
        forgotten.forget_sources();
        let rewritten = folio_org::write(&forgotten);
        if structure(&folio_org::parse(&rewritten)) != structure(&doc) {
            reparse_failures.push(path.display().to_string());
        }
    }
    eprintln!("{} files, {blocks} blocks", files.len());
    for (path, kind, source, written) in canonical_failures.iter().take(40) {
        eprintln!(
            "--- {kind} in {}\n  source:  {source:?}\n  written: {written:?}",
            path.display()
        );
    }
    eprintln!("tables realigned: {}", realigned.len());
    check_tables_with_emacs(&realigned);
    eprintln!("exact failures: {exact_failures:?}");
    eprintln!("canonical mismatches: {}", canonical_failures.len());
    eprintln!("reparse mismatches: {reparse_failures:?}");
    assert!(exact_failures.is_empty());
    assert!(canonical_failures.is_empty());
    assert!(reparse_failures.is_empty());
}

/// Run `org-table-align` in Emacs on each original table and compare with
/// Folio's output. Skipped when Emacs is unavailable. `FOLIO_ORG_LISP`
/// selects an Org checkout; otherwise Emacs's bundled Org is used.
fn check_tables_with_emacs(tables: &[(String, String)]) {
    if tables.is_empty() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("folio-align-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (n, (source, _)) in tables.iter().enumerate() {
        std::fs::write(dir.join(format!("{n}.src")), source).unwrap();
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/align.el");
    let lisp = std::env::var("FOLIO_ORG_LISP").unwrap_or_default();
    let status = std::process::Command::new("emacs")
        .args(["-Q", "--batch", "-l"])
        .arg(&script)
        .arg(&dir)
        .arg(&lisp)
        .stderr(std::process::Stdio::null())
        .status();
    if !status.is_ok_and(|s| s.success()) {
        eprintln!("emacs unavailable; table alignment unchecked");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let mut differ = 0;
    for (n, (_, ours)) in tables.iter().enumerate() {
        let emacs = std::fs::read_to_string(dir.join(format!("{n}.emacs"))).unwrap();
        if &emacs != ours {
            differ += 1;
            eprintln!("--- table differs from Emacs\n  emacs: {emacs:?}\n  ours:  {ours:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(differ, 0, "tables aligned differently from org-table-align");
}
