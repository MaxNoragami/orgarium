//! Seeded random Org-flavoured text for the fuzz tests.

/// SplitMix64: small, fast, and the same on every machine.
pub struct Rng(u64);

impl Rng {
    /// Seeded by `seed` and `FUZZ_SEED`, so a long run can try new inputs.
    pub fn new(seed: u64) -> Self {
        let extra: u64 = std::env::var("FUZZ_SEED")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        Rng((seed ^ extra.rotate_left(32)) ^ 0x9E37_79B9_7F4A_7C15)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `0..n`, or 0 when `n` is 0.
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }

    /// True one time in `n`.
    pub fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    pub fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

/// Number of cases from `FUZZ_CASES`, or `default`.
pub fn cases(default: usize) -> usize {
    std::env::var("FUZZ_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

const STARTS: &[&str] = &[
    "* ",
    "** ",
    "*** TODO ",
    "* DONE ",
    "* NEXT ",
    "*",
    "**",
    "*\t",
    "* [#A] ",
    "* TODO [#B] ",
    "- ",
    "+ ",
    "  - ",
    "1. ",
    "2) ",
    "- [ ] ",
    "- [X] ",
    "  - [-] ",
    "1. [@3] ",
    "- term :: ",
    "  * ",
    "|",
    "| a | b |",
    "|---+---|",
    "|-",
    "  | x |",
    "#+begin_src rust",
    "#+END_SRC",
    "#+begin_quote",
    "#+end_quote",
    "#+BEGIN_EXAMPLE",
    "#+END_EXAMPLE",
    "#+begin_verse",
    "#+end_verse",
    "#+begin_center",
    "#+end_center",
    "#+begin_note",
    "#+end_note",
    "#+BEGIN:",
    "#+begin: clocktable",
    "#+end:",
    "#+begin_",
    "#+end_",
    "#+TODO: A | B",
    "#+TODO: TODO WAIT(w)",
    "#+SEQ_TODO: X Y",
    "#+title: ",
    "#+TITLE:",
    "#+PRIORITIES: A C B",
    "#+key:",
    "#+:",
    "#+",
    ":PROPERTIES:",
    ":END:",
    ":end:",
    ":LOGBOOK:",
    ":ID: 123",
    ":EFFORT: 1:30",
    ":drawer:",
    ":",
    ": fixed",
    "# comment",
    "#",
    "-----",
    "------ x",
    "SCHEDULED: ",
    "DEADLINE: ",
    "CLOSED: ",
    "CLOCK: [2025-01-03 Fri 09:00]--[2025-01-03 Fri 10:30] =>  1:30",
    "CLOCK:",
    "%%(diary)",
    "%%(",
    "[fn:1] ",
    "[fn:",
    "[fn:x]",
    "\\begin{equation}",
    "\\end{equation}",
    "\\begin{",
    "\\end{align*}",
    "$$",
    "\t",
    "    ",
    "",
    "",
];

const WORDS: &[&str] = &[
    "word",
    "TODO",
    "DONE",
    "[#A]",
    "[#Z]",
    "[#",
    ":tag:",
    ":a:b:",
    "::",
    ":",
    "<2026-11-30 Mon>",
    "<2026-11-30 Mon 10:00 +1w>",
    "<2026-11-30 Mon 10:00-11:30>",
    "[2026-11-30 Mon]",
    "<2025-01-06 Mon .+2d/3d>",
    "<2025-01-06 Mon ++1w -2d>",
    "<2026-02-30 Mon>",
    "<2026-11-3",
    "<%%(diary-float t 4 2)>",
    "<2026-11-30>--<2026-12-01>",
    "--",
    "<",
    ">",
    "[",
    "]",
    "[[link][desc]]",
    "[[https://x.org]]",
    "[[file:a.org::*h][/it/]]",
    "[[",
    "]]",
    "][",
    "https://example.org",
    "*bold*",
    "/it/",
    "_u_",
    "+s+",
    "=code=",
    "~verb~",
    "*",
    "=",
    "~",
    "/",
    "\\alpha",
    "\\alpha{}",
    "\\",
    "\\(",
    "\\)",
    "\\[",
    "\\]",
    "$x$",
    "$",
    "$$a$$",
    "$1",
    "\\(b\\)",
    "[fn:1]",
    "[fn::inline]",
    "[1/3]",
    "[50%]",
    "[/]",
    "é",
    "字",
    "😀",
    "e\u{301}",
    "\u{200B}",
    "\u{FEFF}",
    "ﬁ",
    "\t",
    "  ",
    " ",
    "|",
    "||",
    "+",
    "-",
    "::",
    "#+",
    "{",
    "}",
    "(",
    ")",
    "\"",
    "\\\\",
    "src_rust{x}",
    "call_f()",
    "@@html:x@@",
    "<<target>>",
    "<<<radio>>>",
    "{{{macro}}}",
];

const ENDS: &[&str] = &[
    "\n", "\n", "\n", "\n", "\n", "\r\n", "\r", " \n", "\t\n", "  \n",
];

/// One random line, without its newline.
pub fn line(rng: &mut Rng) -> String {
    let mut s = String::from(rng.pick(STARTS));
    if rng.one_in(6) {
        s = s.to_uppercase();
    } else if rng.one_in(8) {
        s = s.to_lowercase();
    }
    for _ in 0..rng.below(7) {
        if !s.is_empty() && !rng.one_in(4) {
            s.push(if rng.one_in(10) { '\t' } else { ' ' });
        }
        s.push_str(rng.pick(WORDS));
    }
    s
}

/// A random document of up to `max` lines.
pub fn document(rng: &mut Rng, max: usize) -> String {
    let mut s = String::new();
    for _ in 0..rng.below(max + 1) {
        s.push_str(&line(rng));
        s.push_str(rng.pick(ENDS));
    }
    if rng.one_in(4) {
        s.pop();
    }
    s
}

/// A random inline string: words with no line structure.
pub fn inline(rng: &mut Rng) -> String {
    let mut s = String::new();
    for _ in 0..rng.below(8) {
        if !rng.one_in(3) {
            s.push(' ');
        }
        s.push_str(rng.pick(WORDS));
    }
    s
}

/// A char boundary of `s` at random.
pub fn boundary(rng: &mut Rng, s: &str) -> usize {
    let mut at = rng.below(s.len() + 1);
    while !s.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// A random char-boundary range of `s`, mostly short.
pub fn range(rng: &mut Rng, s: &str) -> std::ops::Range<usize> {
    let a = boundary(rng, s);
    let most = if rng.one_in(4) { 200 } else { 12 };
    let mut b = (a + rng.below(most)).min(s.len());
    while !s.is_char_boundary(b) {
        b += 1;
    }
    a..b
}

/// Text to put into a document: a line, a fragment, a piece of `seeds`.
pub fn insertion(rng: &mut Rng, seeds: &[String]) -> String {
    match rng.below(6) {
        0 => line(rng) + rng.pick(ENDS),
        1 => rng.pick(WORDS).to_owned(),
        2 => rng.pick(ENDS).to_owned(),
        3 => rng.pick(STARTS).to_owned(),
        4 if !seeds.is_empty() => {
            let seed = &seeds[rng.below(seeds.len())];
            seed[range(rng, seed)].to_owned()
        }
        _ => String::new(),
    }
}

/// `s` with a few random deletions, splices and duplications.
pub fn mutate(rng: &mut Rng, s: &str, seeds: &[String]) -> String {
    let mut s = s.to_owned();
    for _ in 0..1 + rng.below(8) {
        let r = range(rng, &s);
        let with = match rng.below(3) {
            0 => String::new(),
            1 => s[r.clone()].repeat(2),
            _ => insertion(rng, seeds),
        };
        s.replace_range(r, &with);
    }
    s
}

/// Org text in the repository: docs, playbook notes, and parser test strings.
pub fn seeds() -> Vec<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for dir in ["", "docs", "crates/page/tests/playbooks/notes"] {
        out.extend(files(&root.join(dir), "org").iter().map(|p| read(p)));
    }
    for dir in ["crates/org/tests", "crates/org/src"] {
        for path in files(&root.join(dir), "rs") {
            out.extend(literals(&read(&path)).into_iter().filter(|s| s.len() > 2));
        }
    }
    out
}

/// Files in `dir` with extension `ext`, sorted so every run sees them in the same order.
fn files(dir: &std::path::Path, ext: &str) -> Vec<std::path::PathBuf> {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let mut paths: Vec<_> = entries
        .map(|e| {
            e.unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
                .path()
        })
        .filter(|p| p.extension().is_some_and(|e| e == ext))
        .collect();
    paths.sort();
    paths
}

fn read(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Raw `r#"…"#` and plain `"…"` literals in Rust source, unescaped.
fn literals(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(q) = rest.find('"') {
        if rest[..q].ends_with("r#") {
            let body = &rest[q + 1..];
            let Some(end) = body.find("\"#") else { break };
            out.push(body[..end].to_owned());
            rest = &body[end + 2..];
            continue;
        }
        if rest[..q].ends_with('\'') {
            rest = &rest[q + 1..];
            continue;
        }
        let body = &rest[q + 1..];
        let (text, used) = unescape(body);
        out.push(text);
        rest = &body[used..];
    }
    out
}

/// A plain literal's text up to its closing quote, and the bytes used.
fn unescape(body: &str) -> (String, usize) {
    let mut text = String::new();
    let mut chars = body.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return (text, i + 1),
            '\\' => match chars.next() {
                Some((_, 'n')) => text.push('\n'),
                Some((_, 't')) => text.push('\t'),
                Some((_, 'r')) => text.push('\r'),
                Some((_, 'u')) => {
                    let hex: String = chars
                        .by_ref()
                        .map(|(_, c)| c)
                        .skip(1)
                        .take_while(|c| *c != '}')
                        .collect();
                    let c = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32);
                    text.extend(c);
                }
                Some((_, '\n')) => {
                    while chars.clone().next().is_some_and(|(_, c)| c.is_whitespace()) {
                        chars.next();
                    }
                }
                Some((_, c)) => text.push(c),
                None => break,
            },
            c => text.push(c),
        }
    }
    (text, body.len())
}
