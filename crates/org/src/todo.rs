//! TODO states, declared by `#+TODO:` style keywords as `org-set-regexps-and-options` reads them.
use org_model::{Block, BlockKind, Document, DrawerBody, Keyword, LiteralKind};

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

/// The `#+TODO:`, `#+SEQ_TODO:` and `#+TYP_TODO:` keywords among `blocks` and inside their dynamic blocks and drawers, in order.
pub fn todo_declarations(blocks: &[Block]) -> Vec<Keyword> {
    let mut out = Vec::new();
    for b in blocks {
        match &b.kind {
            BlockKind::Keyword(k) if declares(k) => out.push(k.clone()),
            BlockKind::Literal(l) if l.kind == LiteralKind::Dynamic => {
                let body = l.text.split_once('\n').map_or("", |(_, rest)| rest);
                let body = body.trim_end_matches('\n');
                inside(&body[..body.rfind('\n').map_or(0, |n| n + 1)], &mut out);
            }
            BlockKind::Drawer(d) => {
                if let DrawerBody::Lines(lines) = &d.body {
                    inside(lines, &mut out);
                }
            }
            _ => {}
        }
    }
    out
}

fn declares(k: &Keyword) -> bool {
    ["todo", "seq_todo", "typ_todo"]
        .iter()
        .any(|t| k.key.eq_ignore_ascii_case(t))
}

/// The declarations in `text`, the body of a dynamic block or a drawer, read as the blocks it holds.
fn inside(text: &str, out: &mut Vec<Keyword>) {
    if !text.to_ascii_lowercase().contains("todo:") {
        return;
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let cx = crate::parse::Context {
        todo: None,
        top_level: false,
    };
    let doc = crate::parse::blocks(&lines, &cx);
    out.extend(todo_declarations(&doc.blocks));
}

/// TODO states: the open ones, the done ones, and all of them in the order Org reads the declarations: every `#+TYP_TODO:` line, then every `#+TODO:`, then every `#+SEQ_TODO:`, each in file order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TodoKeywords {
    pub open: Vec<String>,
    pub done: Vec<String>,
    pub order: Vec<String>,
}

impl TodoKeywords {
    /// The states the document declares, or TODO and DONE when it declares none.
    pub fn of(doc: &Document) -> Self {
        Self::declared(&doc.blocks).unwrap_or_else(|| Self {
            open: vec!["TODO".into()],
            done: vec!["DONE".into()],
            order: vec!["TODO".into(), "DONE".into()],
        })
    }

    /// The states the declarations among `blocks` give, or `None` without any; an empty one gives none.
    pub fn declared(blocks: &[Block]) -> Option<Self> {
        let declarations = todo_declarations(blocks);
        if declarations.is_empty() {
            return None;
        }
        let (mut open, mut done, mut order) = (Vec::new(), Vec::new(), Vec::new());
        let rank = |k: &Keyword| match k.key.to_ascii_lowercase().as_str() {
            "typ_todo" => 0,
            "todo" => 1,
            _ => 2,
        };
        let mut declarations = declarations;
        declarations.sort_by_key(rank);
        for k in declarations {
            let (o, d) = todo_line(&k.value.text);
            order.extend(o.iter().chain(&d).cloned());
            open.extend(o);
            done.extend(d);
        }
        Some(Self { open, done, order })
    }

    /// Every state, in declaration order.
    pub fn words(&self) -> Vec<String> {
        self.order.clone()
    }

    /// The state after `current` in declaration order, across every declaration, then none, as `org-todo` with `right` and `left` cycles.
    pub fn next(&self, current: Option<&str>, forward: bool) -> Option<String> {
        let all: Vec<&String> = self.order.iter().collect();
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
