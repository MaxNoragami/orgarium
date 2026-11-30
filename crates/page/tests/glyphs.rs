//! No control shows a character as an icon (docs/rendering.org). The
//! check reads the string and char literals of the kit, page and app
//! sources, escapes decoded. A literal passed to a kit control, such as a
//! button's text, label or detail, fails on a lone mark or one at its
//! start or end, such as `×`, `+ Add` or `Type ▾`. Any other literal fails
//! on an arrow, shape or sign at its start or end, such as `↻ weekly`;
//! prose such as `2 × 3` passes.
use std::path::{Path, PathBuf};

/// Calls whose text is a control's content.
const CONTROL_CALLS: [&str; 7] = [
    "Button::new",
    "label",
    "detail",
    "choice",
    "command",
    "control",
    "Dropdown::new",
];

/// Literals allowed to use a character as an icon: the file, the literal, and why.
const EXCEPTIONS: [(&str, &str, &str); 2] = [
    (
        "page/src/dates.rs",
        "↻ {every}{from}",
        "date pill text, not a control: a repeat in a pill (known gap in docs/roadmap.org)",
    ),
    (
        "page/src/dates.rs",
        "↻ {}",
        "date pill text, not a control: a diary date in a pill (known gap in docs/roadmap.org)",
    ),
];

/// A literal: its line, whether it is inside a call to a kit control, and its text.
#[derive(Debug)]
struct Literal {
    line: usize,
    in_control: bool,
    text: String,
}

/// The value of the escape after a backslash at `chars[i]`, and the index after it.
fn escape(chars: &[char], i: usize) -> (Option<char>, usize) {
    match chars.get(i) {
        Some('n') => (Some('\n'), i + 1),
        Some('t') => (Some('\t'), i + 1),
        Some('r') => (Some('\r'), i + 1),
        Some('0') => (Some('\0'), i + 1),
        Some('x') => {
            let hex: String = chars[i + 1..i + 3].iter().collect();
            (
                u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32),
                i + 3,
            )
        }
        Some('u') => {
            let end = (i..chars.len()).find(|&k| chars[k] == '}').unwrap_or(i);
            let hex: String = chars[i + 2..end].iter().collect();
            (
                u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32),
                end + 1,
            )
        }
        Some('\n') => {
            let mut k = i + 1;
            while chars.get(k).is_some_and(|c| c.is_whitespace()) {
                k += 1;
            }
            (None, k)
        }
        Some(&c) => (Some(c), i + 1),
        None => (None, i),
    }
}

/// The name called by a `(` at `chars[i]`: the path just before it, such as `ui_kit::Button::new`.
fn callee(chars: &[char], i: usize) -> String {
    let mut k = i;
    while k > 0 && (chars[k - 1].is_alphanumeric() || "_:!".contains(chars[k - 1])) {
        k -= 1;
    }
    chars[k..i].iter().collect()
}

/// Whether a call to `name` makes a control's content.
fn is_control(name: &str) -> bool {
    CONTROL_CALLS
        .iter()
        .any(|c| name == *c || name.ends_with(&format!("::{c}")))
}

/// A quoted string whose opening `"` is at `chars[i]`: its text, escapes decoded, and the index of its closing `"`.
fn string_at(chars: &[char], mut i: usize) -> (String, usize) {
    let mut text = String::new();
    i += 1;
    while i < chars.len() && chars[i] != '"' {
        if chars[i] == '\\' {
            let (ch, to) = escape(chars, i + 1);
            text.extend(ch);
            i = to;
        } else {
            text.push(chars[i]);
            i += 1;
        }
    }
    (text, i)
}

/// A raw string whose `r` is at `chars[i]`: its text and the index of its last character, if it is one.
fn raw_at(chars: &[char], i: usize) -> Option<(String, usize)> {
    let hashes = chars[i + 1..].iter().take_while(|c| **c == '#').count();
    if chars.get(i + 1 + hashes) != Some(&'"') {
        return None;
    }
    let close: Vec<char> = std::iter::once('"')
        .chain(std::iter::repeat_n('#', hashes))
        .collect();
    let start = i + 2 + hashes;
    let end = (start..chars.len())
        .find(|&k| chars[k..].starts_with(&close))
        .unwrap_or(chars.len());
    Some((chars[start..end].iter().collect(), end + close.len() - 1))
}

/// A char literal whose `'` is at `chars[i]`: its character and the index of its closing `'`; a lifetime is none.
fn char_at(chars: &[char], i: usize) -> Option<(String, usize)> {
    let (ch, end) = match chars.get(i + 1) {
        Some('\\') => escape(chars, i + 2),
        Some(&ch) if chars.get(i + 2) == Some(&'\'') => (Some(ch), i + 2),
        _ => return None,
    };
    (chars.get(end) == Some(&'\'')).then(|| (ch.map(String::from).unwrap_or_default(), end))
}

/// The string and char literals of Rust source `src`, outside comments.
fn literals(src: &str) -> Vec<Literal> {
    let chars: Vec<char> = src.chars().collect();
    let (mut out, mut calls, mut i) = (Vec::new(), Vec::<String>::new(), 0);
    let line = |k: usize| 1 + chars[..k].iter().filter(|c| **c == '\n').count();
    let ident = |k: usize| k > 0 && (chars[k - 1].is_alphanumeric() || chars[k - 1] == '_');
    while i < chars.len() {
        let next = chars.get(i + 1).copied();
        let in_control = calls.iter().any(|c| is_control(c));
        let found = match chars[i] {
            '/' if next == Some('/') => {
                i = (i..chars.len())
                    .find(|&k| chars[k] == '\n')
                    .unwrap_or(chars.len());
                None
            }
            '/' if next == Some('*') => {
                i = (i + 2..chars.len())
                    .find(|&k| chars[k - 1] == '*' && chars[k] == '/')
                    .unwrap_or(chars.len());
                None
            }
            '(' => {
                calls.push(callee(&chars, i));
                None
            }
            ')' => {
                calls.pop();
                None
            }
            'r' if !ident(i) && matches!(next, Some('"' | '#')) => raw_at(&chars, i),
            '"' => Some(string_at(&chars, i)),
            '\'' => char_at(&chars, i),
            _ => None,
        };
        if let Some((text, end)) = found {
            out.push(Literal {
                line: line(i),
                in_control,
                text,
            });
            i = end;
        }
        i += 1;
    }
    out
}

/// `text` with each format placeholder, such as `{}` or `{shown}`, read as a word: it stands for a value.
fn values_as_words(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in text.chars() {
        match c {
            '{' => inside = true,
            '}' if inside => {
                inside = false;
                out.push('v');
            }
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

/// The literals in `src`, a file at `path` under `crates/`, that use a character as an icon.
fn glyphs(path: &str, src: &str) -> Vec<String> {
    literals(src)
        .into_iter()
        .filter(|l| {
            let text = values_as_words(&l.text);
            let bad = match l.in_control {
                true => ui_kit::icon::is_glyph(&text),
                false => ui_kit::icon::has_edge_symbol(&text),
            };
            bad && !EXCEPTIONS
                .iter()
                .any(|(f, t, _)| *f == path && *t == l.text)
        })
        .map(|l| format!("{path}:{}: {:?}", l.line, l.text))
        .collect()
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_control_shows_a_character_as_an_icon() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for dir in ["kit/src", "page/src", "app/src"] {
        sources(&root.join(dir), &mut files);
    }
    assert!(files.len() > 20, "found the sources");
    let mut found = Vec::new();
    for file in files {
        let rel = file.strip_prefix(&root).unwrap().to_string_lossy();
        let rel = rel.replace('\\', "/");
        found.extend(glyphs(&rel, &std::fs::read_to_string(&file).unwrap()));
    }
    assert!(
        found.is_empty(),
        "draw a ui_kit::Icon instead:\n{}",
        found.join("\n")
    );
}

#[test]
fn glyphs_in_control_content_are_caught_escaped_or_as_chars() {
    let caught = [
        r#"Button::new("x", "×", p)"#,
        r#"Button::new("x", "\u{25BE}", p)"#,
        r#"Button::new(id, format!("{shown}  ▾"), p)"#,
        r#"b.label('×')"#,
        r#"b.detail('\u{2713}')"#,
        r#"Button::new("add", "+ Add end", p)"#,
        r#"Button::new("x", "+", p)"#,
        r#"let s = "↻ weekly";"#,
        r#"let s = '\u{2192}';"#,
    ];
    for src in caught {
        assert_eq!(glyphs("page/src/view.rs", src).len(), 1, "{src}");
    }
}

#[test]
fn prose_comments_and_named_exceptions_pass() {
    let fine = [
        r#"Button::new("x", "2 × 3", p)"#,
        r#"let s = "2 × 3 and 4 → 5";"#,
        "// Button::new(\"x\", \"×\", p)",
        "/* \"‹\" */ fn f<'a>(x: &'a str) {}",
        r#"Button::new("x", "Done", p).about("Write the date  Enter")"#,
        r#"let colon = ":";"#,
        r#"let s = r"plain";"#,
    ];
    for src in fine {
        assert!(glyphs("page/src/view.rs", src).is_empty(), "{src}");
    }
    assert!(glyphs("page/src/dates.rs", r#"format!("↻ {}", x)"#).is_empty());
    assert_eq!(
        glyphs("page/src/view.rs", r#"format!("↻ {}", x)"#).len(),
        1,
        "the exception names its file"
    );
    assert_eq!(
        glyphs("page/src/dates.rs", r#"format!("↻ {x}")"#).len(),
        1,
        "and its literal"
    );
}

#[test]
fn literals_keep_their_lines() {
    let src = "let a = 1;\nlet b = \"one\\\n  two\";\nlet c = \"×\";\n";
    let lits = literals(src);
    assert_eq!(lits.len(), 2);
    assert_eq!((lits[0].line, lits[0].text.as_str()), (2, "onetwo"));
    assert_eq!(lits[1].line, 4);
}
