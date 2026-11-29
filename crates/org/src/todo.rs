//! TODO states, declared by `#+TODO:` style keywords as `org-set-regexps-and-options` reads them.
use org_model::{Block, BlockKind, Document};

/// `word` without a trailing `(…)` key and logging suffix, as `WAIT` from `WAIT(w@/!)`.
pub fn todo_name(word: &str) -> &str {
    match word.find('(') {
        Some(open) if word.len() - open >= 2 && word.ends_with(')') => &word[..open],
        _ => word,
    }
}

/// The open and done states of one `#+TODO:` value: done after the first `|`, or else the last word.
pub fn todo_line(value: &str) -> (Vec<String>, Vec<String>) {
    let words: Vec<&str> = value.split_whitespace().collect();
    let names = |ws: &[&str]| -> Vec<String> {
        ws.iter()
            .filter(|w| **w != "|")
            .map(|w| todo_name(w))
            .filter(|n| !n.is_empty())
            .map(String::from)
            .collect()
    };
    let all = names(&words);
    let after = words
        .iter()
        .position(|w| *w == "|")
        .map(|bar| names(&words[bar + 1..]));
    let done = match after {
        Some(after) if !after.is_empty() => after,
        _ => all.last().cloned().into_iter().collect(),
    };
    let open = all.into_iter().filter(|n| !done.contains(n)).collect();
    (open, done)
}

/// Is `b` a `#+TODO:`, `#+SEQ_TODO:` or `#+TYP_TODO:` keyword?
pub fn is_todo_declaration(b: &Block) -> bool {
    matches!(&b.kind, BlockKind::Keyword(k)
        if ["todo", "seq_todo", "typ_todo"].iter().any(|t| k.key.eq_ignore_ascii_case(t)))
}

/// TODO states: open ones, then done ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TodoKeywords {
    pub open: Vec<String>,
    pub done: Vec<String>,
}

impl TodoKeywords {
    /// The states the document declares, or TODO and DONE when it declares none.
    pub fn of(doc: &Document) -> Self {
        Self::declared(&doc.blocks).unwrap_or_else(|| Self {
            open: vec!["TODO".into()],
            done: vec!["DONE".into()],
        })
    }

    /// The states the declarations among `blocks` give, or `None` without any; an empty one gives none.
    pub fn declared(blocks: &[Block]) -> Option<Self> {
        let mut out: Option<Self> = None;
        for b in blocks.iter().filter(|b| is_todo_declaration(b)) {
            let BlockKind::Keyword(k) = &b.kind else {
                continue;
            };
            let (open, done) = todo_line(&k.value.text);
            let all = out.get_or_insert(Self {
                open: Vec::new(),
                done: Vec::new(),
            });
            all.open.extend(open);
            all.done.extend(done);
        }
        out
    }

    /// Every state, open ones first.
    pub fn words(&self) -> Vec<String> {
        self.open.iter().chain(&self.done).cloned().collect()
    }

    /// The state after `current`, cycling through none at the end.
    pub fn next(&self, current: Option<&str>, forward: bool) -> Option<String> {
        let all: Vec<&String> = self.open.iter().chain(&self.done).collect();
        let at = current.and_then(|c| all.iter().position(|k| *k == c));
        let n = all.len() as isize + 1;
        let i = at.map_or(0, |i| i as isize + 1);
        let next = (i + if forward { 1 } else { -1 }).rem_euclid(n);
        (next > 0).then(|| all[next as usize - 1].clone())
    }

    pub fn is_done(&self, keyword: &str) -> bool {
        self.done.iter().any(|d| d == keyword)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffixes_go_only_when_complete() {
        assert_eq!(todo_name("WAIT(w@/!)"), "WAIT");
        assert_eq!(todo_name("E(f)(g)"), "E");
        assert_eq!(todo_name("WAIT("), "WAIT(");
        assert_eq!(todo_name("("), "(");
        assert_eq!(todo_name("X(y)z"), "X(y)z");
        assert_eq!(todo_name("(x)"), "");
    }

    #[test]
    fn bars_split_only_as_whole_words_and_never_become_states() {
        let line = |v: &str| todo_line(v);
        assert_eq!(
            line("TODO(t)| DONE"),
            (vec!["TODO(t)|".into()], vec!["DONE".into()])
        );
        assert_eq!(line("A B"), (vec!["A".into()], vec!["B".into()]));
        assert_eq!(
            line("A | B | C"),
            (vec!["A".into()], vec!["B".into(), "C".into()])
        );
        assert_eq!(line("A |"), (vec![], vec!["A".into()]));
        assert_eq!(line("| |"), (vec![], vec![]));
        assert_eq!(line(""), (vec![], vec![]));
    }
}
