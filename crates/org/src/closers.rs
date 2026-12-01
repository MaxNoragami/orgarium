//! A text read for objects, with where its closers are. An opener looks for its closer through here, and the answer serves every later opener of that kind until the closer it found, so a paragraph full of unclosed openers reads in time in step with its length.
use std::collections::HashMap;

/// Text read for objects, and the closers already looked for in it.
pub(crate) struct Source<'a> {
    pub(crate) s: &'a str,
    /// The last answer for each closer: looked for from this offset, and found here or nowhere after it.
    found: Vec<(Closer, usize, Option<usize>)>,
    /// For each kind of opening bracket, the offset of the close that pairs with the open at an offset.
    pairs: Vec<(u8, HashMap<usize, usize>)>,
}

/// What an opener looks for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Closer {
    Text(&'static str),
    Emphasis(u8),
}

impl<'a> Source<'a> {
    pub(crate) fn new(s: &'a str) -> Self {
        Source {
            s,
            found: Vec::new(),
            pairs: Vec::new(),
        }
    }

    /// Where `needle` next starts at or after `from`.
    pub(crate) fn find(&mut self, from: usize, needle: &'static str) -> Option<usize> {
        self.first(Closer::Text(needle), from, |s| {
            let at = s.as_bytes()[from..]
                .windows(needle.len())
                .position(|w| w == needle.as_bytes());
            at.map(|at| at + from)
        })
    }

    /// Where an emphasis `mark` that can close next is, at or after `from`: after a character that is no space, and before a space, the end, or Org's closing punctuation.
    pub(crate) fn emphasis_close(&mut self, from: usize, mark: u8) -> Option<usize> {
        self.first(Closer::Emphasis(mark), from, |s| {
            let b = s.as_bytes();
            (from.max(1)..b.len()).find(|&k| {
                b[k] == mark
                    && !s[..k].chars().next_back().is_some_and(crate::inline::is_ws)
                    && s[k + 1..]
                        .chars()
                        .next()
                        .is_none_or(|a| crate::inline::is_ws(a) || crate::inline::POST.contains(a))
            })
        })
    }

    /// The offset of the close that pairs with the bracket `open` at `at`, counting only that kind of bracket, as `org-element--parse-paired-brackets` does.
    pub(crate) fn pair(&mut self, at: usize, open: u8) -> Option<usize> {
        if self.s.as_bytes().get(at) != Some(&open) {
            return None;
        }
        if !self.pairs.iter().any(|p| p.0 == open) {
            let pairs = pairs(self.s.as_bytes(), open);
            self.pairs.push((open, pairs));
        }
        let (_, pairs) = self.pairs.iter().find(|p| p.0 == open)?;
        pairs.get(&at).copied()
    }

    /// The first offset `search` finds, or the one it found last when no closer can lie between.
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
        let found = search(self.s);
        work::add(found.unwrap_or(self.s.len()).saturating_sub(from));
        match known {
            Some(entry) => *entry = (key, from, found),
            None => self.found.push((key, from, found)),
        }
        found
    }
}

/// Every pair of `open` and its close in `b`, by a stack: the close an open pairs with is the first after it that leaves no more opens than closes between.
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

/// The bytes the closer searches read, counted in tests.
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

    /// The bytes the closer searches read in parsing `s` and finding its spans.
    fn work(s: &str) -> usize {
        BYTES.with(|b| b.set(0));
        crate::inline::parse(s);
        crate::spans::spans(s);
        BYTES.with(|b| b.get())
    }

    #[test]
    fn unclosed_openers_cost_in_step_with_the_paragraph() {
        let openers = [
            "{{{m( ", "src_sh{ ", "call_f( ", "src_sh[ ", "[fn:: ", "[fn:x:", "[a ", "[[a ",
            "\\( ", "\\[ ", "$$a ", "@@b:x ", "*a ", "/a ", "=a ", "~a ",
        ];
        for opener in openers {
            let short = work(&opener.repeat(500));
            let long = work(&opener.repeat(2000));
            assert!(
                long <= 5 * short.max(1),
                "{opener:?}: {short} bytes read for 500, {long} for 2000"
            );
        }
    }
}
