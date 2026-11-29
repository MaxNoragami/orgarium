//! Small inputs with what Emacs's `org-element` reads in them, checked against Emacs when it is installed.
use org_model::{AtomKind, BlockKind, MarkKind};
use org_syntax::spans::{Span, SpanKind};
use std::path::Path;

/// The Org release the expectations are taken from, with Emacs 29.3.
const TARGET: &str = "9.6";

/// Each case: a name, Org text, and the lines `oracle.el` prints for it under Org `TARGET`.
const CASES: &[(&str, &str, &str)] = &[
    (
        "heading separators",
        "* TODO  [#A] two spaces\n* TODO \t[#B]\tx\n*  TODO y\n* [#A]x\n* [#字] wide\n\
         * TODO\n* TODO \n* TODO :t:\n*  :g:\n* TODO  a  :t:\n*   \n* x\t:t:\n",
        "HEADLINE\tTODO\tA\ttwo spaces\t\nHEADLINE\tTODO\tB\tx\t\nHEADLINE\tTODO\t-\ty\t\n\
         HEADLINE\t-\tA\tx\t\nHEADLINE\t-\t字\twide\t\nHEADLINE\t-\t-\tTODO\t\n\
         HEADLINE\tTODO\t-\t\t\nHEADLINE\tTODO\t-\t:t:\t\nHEADLINE\t-\t-\t\tg\n\
         HEADLINE\tTODO\t-\ta\tt\nHEADLINE\t-\t-\t\t\nHEADLINE\t-\t-\tx\tt\n",
    ),
    (
        "todo keys and logging",
        "#+TODO: TODO(t) WAIT(w@/!) | DONE(d!)\n* WAIT a\n* TODO b\n* DONE c\n",
        "HEADLINE\tWAIT\t-\ta\t\nHEADLINE\tTODO\t-\tb\t\nHEADLINE\tDONE\t-\tc\t\n",
    ),
    (
        "todo words with an open parenthesis",
        "#+TODO: WAIT( ( A(a) | B\n* WAIT( x\n* ( y\n* A z\n* B w\n",
        "HEADLINE\tWAIT(\t-\tx\t\nHEADLINE\t(\t-\ty\t\nHEADLINE\tA\t-\tz\t\nHEADLINE\tB\t-\tw\t\n",
    ),
    (
        "todo suffixes and a bar inside a word",
        "#+TODO: X(y)z E(f)(g) TODO(t)| DONE\n* X(y)z a\n* E b\n* TODO(t)| c\n* TODO d\n",
        "HEADLINE\tX(y)z\t-\ta\t\nHEADLINE\tE\t-\tb\t\nHEADLINE\tTODO(t)|\t-\tc\t\n\
         HEADLINE\t-\t-\tTODO d\t\n",
    ),
    (
        "a todo line in a source block declares nothing",
        "#+begin_src org\n#+TODO: A | B\n#+end_src\n* A x\n* TODO y\n",
        "HEADLINE\t-\t-\tA x\t\nHEADLINE\tTODO\t-\ty\t\n",
    ),
    (
        "a todo line in a quote declares",
        "#+begin_quote\n#+TODO: A B\n#+end_quote\n* A x\n* TODO y\n",
        "HEADLINE\tA\t-\tx\t\nHEADLINE\t-\t-\tTODO y\t\n",
    ),
    (
        "todo lines in dynamic blocks and drawers declare",
        "#+begin: clocktable\n#+TODO: A | B\n#+end:\n:LOGBOOK:\n#+TODO: C D\n:END:\n\
         #+begin: x\n:drawer:\n#+TODO: E F\n:end:\n#+end:\n* A x\n* C y\n* E z\n",
        "HEADLINE\tA\t-\tx\t\nHEADLINE\tC\t-\ty\t\nHEADLINE\tE\t-\tz\t\n",
    ),
    (
        "a todo line in a source block in a drawer declares nothing",
        ":drawer:\n#+begin_src org\n#+TODO: A | B\n#+end_src\n:end:\n* A x\n",
        "HEADLINE\t-\t-\tA x\t\n",
    ),
    (
        "a todo line makes a property drawer a plain drawer that declares",
        "* h\n:PROPERTIES:\n#+TODO: A | B\n:END:\n* A x\n",
        "HEADLINE\t-\t-\th\t\nHEADLINE\tA\t-\tx\t\n",
    ),
    (
        "an empty todo line declares no states",
        "#+TODO:\n* TODO x\n",
        "HEADLINE\t-\t-\tTODO x\t\n",
    ),
    (
        "a second bar is no state",
        "#+TODO: A | B | C\n* B x\n* C y\n* | z\n* A |\n",
        "HEADLINE\tB\t-\tx\t\nHEADLINE\tC\t-\ty\t\nHEADLINE\t-\t-\t| z\t\nHEADLINE\tA\t-\t|\t\n",
    ),
    (
        "four-digit years",
        "[-124-11-25] <+124-11-25 Mon> [0124-1a-25] <2026-11-30 Mon> [0124-11-25]\n",
        "timestamp\t<2026-11-30 Mon>\ntimestamp\t[0124-11-25]\n",
    ),
    (
        "zero-width spaces at emphasis",
        "a\u{200b}*bc*\u{200b}de\n\n\u{200b}*d* x\n\n*b*\u{200b}\u{200b}x\n",
        "TEXT\ta<ZWSP>\nbold\t*bc*\nTEXT\t<ZWSP>de\nTEXT\t<ZWSP>\nbold\t*d*\nbold\t*b*\n\
         TEXT\t<ZWSP><ZWSP>x\n",
    ),
    (
        "bold inside and around a link",
        "[[k][ *x* ]] and *[[k][ y ]]*\n",
        "link\t[[k][ *x* ]]\nbold\t*x*\nbold\t*[[k][ y ]]*\nlink\t[[k][ y ]]\n",
    ),
    (
        "entities",
        "\\alpha{}l and \\alpha b\n",
        "entity\t\\alpha{}\nentity\t\\alpha\n",
    ),
];

fn show(s: &str) -> String {
    s.trim_matches([' ', '\t', '\n', '\r'])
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
fn objects(
    s: &str,
    spans: &[Span],
    range: std::ops::Range<usize>,
    text: bool,
    out: &mut Vec<String>,
) {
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

/// What `oracle.el` would print for `src`, from our parse.
fn ours(src: &str) -> String {
    let mut out = Vec::new();
    for block in org_syntax::parse(src).blocks {
        let source = block.source.unwrap_or_default();
        match &block.kind {
            BlockKind::Heading(h) => {
                let title = org_syntax::write_inline(&h.title);
                out.push(format!(
                    "HEADLINE\t{}\t{}\t{}\t{}",
                    h.keyword.as_deref().unwrap_or("-"),
                    h.priority.map_or("-".into(), String::from),
                    title,
                    h.tags.join(":")
                ));
                let spans = org_syntax::spans::spans(&title);
                objects(&title, &spans, 0..title.len(), false, &mut out);
            }
            BlockKind::Paragraph(_) => {
                let spans = org_syntax::spans::spans(&source);
                objects(&source, &spans, 0..source.len(), true, &mut out);
            }
            _ => {}
        }
    }
    out.iter().map(|l| format!("{l}\n")).collect()
}

#[test]
fn we_read_the_cases_as_emacs_does() {
    for (name, src, expected) in CASES {
        assert_eq!(ours(src), *expected, "{name}");
    }
}

#[test]
fn emacs_reads_the_cases_as_expected() {
    let dir = std::env::temp_dir().join(format!("org-oracle-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let files: Vec<_> = (0..CASES.len())
        .map(|n| dir.join(format!("{n}.org")))
        .collect();
    for (file, (_, src, _)) in files.iter().zip(CASES) {
        std::fs::write(file, src).unwrap();
    }
    let out = dir.join("out.txt");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/oracle.el");
    let run = std::process::Command::new("emacs")
        .args(["-Q", "--batch", "-l"])
        .arg(&script)
        .arg(&out)
        .arg(std::env::var("ORG_LISP").unwrap_or_default())
        .args(&files)
        .output();
    let run = match run {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("SKIPPED: emacs is not on PATH ({e})");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        r => r.expect("emacs runs"),
    };
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        run.status.success(),
        "oracle.el failed ({}):\n{stderr}",
        run.status
    );
    let text = std::fs::read_to_string(&out).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (version, text) = text.split_once('\n').unwrap_or_default();
    let version = version.trim_start_matches("ORG\t");
    let mut emacs = text.split("FILE\t").skip(1);
    for (_, (name, _, expected)) in files.iter().zip(CASES) {
        let section = emacs.next().unwrap_or_default();
        let lines = section.split_once('\n').map_or("", |(_, rest)| rest);
        assert_eq!(
            lines, *expected,
            "Org {version} on {name}; the cases are taken from Org {TARGET}"
        );
    }
}
