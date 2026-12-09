//! Finding the closing delimiters of inline objects. Each search is remembered
//! and reused by every opener before the closer, so a long line is scanned in
//! linear time, not quadratic.
use std::collections::HashMap;
use std::ops::Range;

/// Deeper contents read as text. Emacs stops at `max-lisp-eval-depth` near 200 nested footnotes.
pub(crate) const MAX_DEPTH: usize = 100;

pub(crate) struct Text<'a> {
    root: &'a str,
    /// For each closer, its last search: where it started, and where it found
    /// the closer, or `None` if nowhere after.
    found: Vec<(Closer, usize, Option<usize>)>,
    /// Per opening bracket kind, open offset to its paired close.
    pairs: Vec<(u8, HashMap<usize, usize>)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Closer {
    Text(&'static str),
    Any(&'static [u8]),
    Emphasis(u8),
    AngleEnd,
}

impl<'a> Text<'a> {
    pub(crate) fn new(root: &'a str) -> Self {
        Text {
            root,
            found: Vec::new(),
            pairs: Vec::new(),
        }
    }

    pub(crate) fn source(&mut self) -> Source<'_, 'a> {
        let s = self.root;
        Source {
            s,
            base: 0,
            depth: 0,
            text: self,
            tails: HashMap::new(),
            run_ok: None,
        }
    }

    /// Reuses the last answer when no closer can lie between.
    fn first(
        &mut self,
        key: Closer,
        from: usize,
        search: impl FnOnce(&str) -> Option<usize>,
    ) -> Option<usize> {
        let known = self.found.iter_mut().find(|e| e.0 == key);
        if let Some((_, at, found)) = &known
            && *at <= from
            && found.is_none_or(|f| from <= f)
        {
            return *found;
        }
        let found = search(self.root);
        work::add(found.unwrap_or(self.root.len()).saturating_sub(from));
        match known {
            Some(entry) => *entry = (key, from, found),
            None => self.found.push((key, from, found)),
        }
        found
    }

    fn pair(&mut self, at: usize, open: u8) -> Option<usize> {
        if !self.pairs.iter().any(|p| p.0 == open) {
            let pairs = pairs(self.root.as_bytes(), open);
            self.pairs.push((open, pairs));
        }
        let (_, pairs) = self.pairs.iter().find(|p| p.0 == open)?;
        pairs.get(&at).copied()
    }
}

/// One object's contents; its closers come from the whole text it lies in.
pub(crate) struct Source<'t, 'a> {
    pub(crate) s: &'a str,
    base: usize,
    pub(crate) depth: usize,
    text: &'t mut Text<'a>,
    /// Where a path continuing from each offset may last end, as `link::plain_path_end` reads it.
    pub(crate) tails: HashMap<usize, Option<usize>>,
    /// The last plain path run's end, and its last character that may end a path.
    pub(crate) run_ok: Option<(usize, Option<usize>)>,
}

impl<'a> Source<'_, 'a> {
    pub(crate) fn inside(&mut self, range: Range<usize>) -> Source<'_, 'a> {
        Source {
            s: &self.s[range.clone()],
            base: self.base + range.start,
            depth: self.depth + 1,
            text: &mut *self.text,
            tails: HashMap::new(),
            run_ok: None,
        }
    }

    fn local(&self, at: Option<usize>, len: usize) -> Option<usize> {
        at.filter(|&a| a + len <= self.base + self.s.len())
            .map(|a| a - self.base)
    }

    pub(crate) fn find(&mut self, from: usize, needle: &'static str) -> Option<usize> {
        let from = self.base + from;
        let at = self.text.first(Closer::Text(needle), from, |s| {
            let at = s.as_bytes()[from..]
                .windows(needle.len())
                .position(|w| w == needle.as_bytes());
            at.map(|at| at + from)
        });
        self.local(at, needle.len())
    }

    pub(crate) fn find_any(&mut self, from: usize, set: &'static [u8]) -> Option<usize> {
        let from = self.base + from;
        let at = self.text.first(Closer::Any(set), from, |s| {
            let at = s.as_bytes()[from..].iter().position(|b| set.contains(b));
            at.map(|at| at + from)
        });
        self.local(at, 1)
    }

    /// Org's closing rule: after a non-space, before a space, the end, or closing punctuation.
    pub(crate) fn emphasis_close(&mut self, from: usize, mark: u8) -> Option<usize> {
        let ok_before =
            |s: &str, k: usize| !s[..k].chars().next_back().is_some_and(crate::inline::is_ws);
        let gfrom = self.base + from;
        let found = self.text.first(Closer::Emphasis(mark), gfrom, |s| {
            let b = s.as_bytes();
            (gfrom.max(1)..b.len()).find(|&k| {
                b[k] == mark
                    && ok_before(s, k)
                    && s[k + 1..]
                        .chars()
                        .next()
                        .is_none_or(|a| crate::inline::is_ws(a) || crate::inline::POST.contains(a))
            })
        });
        let last =
            self.s.len().checked_sub(1).filter(|&k| {
                k >= from.max(1) && self.s.as_bytes()[k] == mark && ok_before(self.s, k)
            });
        self.local(found, 1).or(last)
    }

    /// Closing `>` of an angle link whose path starts at `from`, as `org-link-angle-re` reads it.
    pub(crate) fn angle_close(&mut self, from: usize) -> Option<usize> {
        let gfrom = self.base + from;
        let found = self.text.first(Closer::AngleEnd, gfrom, |s| {
            let b = s.as_bytes();
            let mut k = gfrom;
            while k < b.len() {
                match b[k] {
                    b'>' => return Some(k),
                    b'\n' => {
                        let mut j = k + 1;
                        while matches!(b.get(j), Some(b' ' | b'\t')) {
                            j += 1;
                        }
                        if matches!(b.get(j), None | Some(b'>' | b'\n')) {
                            return Some(k);
                        }
                        k = j + 1;
                    }
                    _ => k += 1,
                }
            }
            None
        });
        let at = self.local(found, 1)?;
        (self.s.as_bytes()[at] == b'>').then_some(at)
    }

    /// Counts only this kind of bracket, as `org-element--parse-paired-brackets` does.
    pub(crate) fn pair(&mut self, at: usize, open: u8) -> Option<usize> {
        if self.s.as_bytes().get(at) != Some(&open) {
            return None;
        }
        let close = self.text.pair(self.base + at, open);
        self.local(close, 1)
    }
}

fn pairs(b: &[u8], open: u8) -> HashMap<usize, usize> {
    work::add(b.len());
    let close = match open {
        b'(' => b')',
        b'[' => b']',
        _ => b'}',
    };
    let mut stack = Vec::new();
    let mut out = HashMap::new();
    for (k, &c) in b.iter().enumerate() {
        if c == open {
            stack.push(k);
        } else if c == close
            && let Some(o) = stack.pop()
        {
            out.insert(o, k);
        }
    }
    out
}

/// Bytes the look-aheads read, counted in tests.
pub(crate) mod work {
    #[cfg(test)]
    thread_local! {
        pub(crate) static BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[cfg(test)]
    pub(crate) fn add(n: usize) {
        BYTES.with(|b| b.set(b.get() + n));
    }

    #[cfg(not(test))]
    pub(crate) fn add(_: usize) {}
}

#[cfg(test)]
mod tests {
    use super::work::BYTES;

    fn work(s: &str) -> usize {
        BYTES.with(|b| b.set(0));
        crate::inline::parse(s);
        crate::spans::spans(s);
        BYTES.with(|b| b.get())
    }

    /// Shapes that each once read quadratically.
    fn shapes(n: usize) -> Vec<(&'static str, String)> {
        let repeated = [
            "{{{m( ",
            "src_sh{ ",
            "call_f( ",
            "src_sh[ ",
            "[fn:: ",
            "[fn:x:",
            "[a ",
            "[[a ",
            "\\( ",
            "\\[ ",
            "$$a ",
            "@@b:x ",
            "*a ",
            "/a ",
            "=a ",
            "~a ",
            "[x ",
            "src_",
            "call_",
            "<%%( ",
            "http:/",
            "http:/(a)",
            "(http:/",
            "http:/.",
            "[[a\\[",
            "<<a ",
            "\\a{x",
            "$a ",
            "<2026-12-01 ",
            "<http: ",
            "<http:\n",
            "[1/",
        ];
        let mut all: Vec<(&'static str, String)> =
            repeated.iter().map(|s| (*s, s.repeat(n))).collect();
        all.push((
            "unclosed angle links over lines",
            format!("{}{}\n>", "<http: ".repeat(n), "\na".repeat(n)),
        ));
        all.push((
            "nested [fn::",
            format!("{}x{}", "[fn::".repeat(n), "]".repeat(n)),
        ));
        all.push((
            "nested *",
            format!("{}x{}", "*a ".repeat(n), " a*".repeat(n)),
        ));
        all.push(("[x then ]", format!("{}]", "[x ".repeat(n))));
        all.push((
            "http: then dots",
            format!("{}{}", "http:/".repeat(n), ".".repeat(n)),
        ));
        all.push(("[[ then backslashes", format!("[[{}x]]", "\\".repeat(n))));
        all
    }

    #[test]
    fn look_ahead_costs_in_step_with_the_paragraph() {
        for ((name, short), (_, long)) in shapes(500).into_iter().zip(shapes(2000)) {
            let (short, long) = (work(&short), work(&long));
            assert!(
                long <= 5 * short.max(1),
                "{name:?}: {short} bytes read for 500, {long} for 2000"
            );
        }
    }

    #[test]
    fn objects_nest_up_to_a_depth_and_read_deeper_contents_as_text() {
        let n = 200_000;
        let s = format!("{}x{}", "[fn::".repeat(n), "]".repeat(n));
        let rich = crate::inline::parse(&s);
        assert_eq!(rich.marks.len(), super::MAX_DEPTH + 1);
        let mut spans = crate::spans::spans(&s);
        let mut depth = 0;
        while let Some(crate::spans::Span {
            kind: crate::spans::SpanKind::Mark { children, .. },
            ..
        }) = spans.pop()
        {
            depth += 1;
            spans = children;
        }
        assert_eq!(depth, super::MAX_DEPTH + 1);
    }
}
