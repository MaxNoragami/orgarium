//! Revisions of a written note that leave it as it was: words deleted
//! and retyped across the note, and edits inside code blocks, undone.
use crate::{Step, Target};
use org_model::{BlockKind, Document, Rich};

/// Words worth editing: at least four letters, outside atoms.
fn words(r: &Rich) -> Vec<String> {
    r.text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 4)
        .map(String::from)
        .collect()
}

/// Steps that revise `doc` and leave it as it was: each edit deletes or
/// replaces a word, then types it again. Words appear once in the whole
/// note, so targets are unambiguous; they jump between the start and the
/// end so navigation crosses blocks of every kind.
pub fn revise(doc: &Document, edits: usize) -> Vec<Step> {
    let source = org_syntax::write(doc);
    let mut candidates: Vec<String> = doc
        .blocks
        .iter()
        .filter_map(|b| match &b.kind {
            BlockKind::Heading(h) => Some(&h.title),
            BlockKind::Paragraph(p) => Some(&p.text),
            BlockKind::ListItem(i) => Some(&i.text),
            _ => None,
        })
        .flat_map(words)
        .filter(|w| source.matches(w.as_str()).count() == 1)
        .collect();
    candidates.dedup();
    let n = candidates.len();
    let mut steps = vec![Step::Say("Revising".into())];
    for k in 0..edits.min(n) {
        let idx = if k % 2 == 0 {
            (k / 2 * 7) % n
        } else {
            n - 1 - (k / 2 * 5) % n
        };
        let word = candidates[idx].clone();
        let start = Target::Text {
            text: word.clone(),
            nth: 0,
            end: false,
        };
        let end = Target::Text {
            text: word.clone(),
            nth: 0,
            end: true,
        };
        match k % 4 {
            0 => {
                steps.push(Step::GoTo(end));
                steps.push(Step::Keys("ctrl-backspace".into()));
                steps.push(Step::Type(word));
            }
            1 => {
                steps.push(Step::GoTo(start));
                steps.push(Step::Keys("ctrl-shift-right".into()));
                steps.push(Step::Type(word));
            }
            2 => {
                steps.push(Step::Click {
                    target: start,
                    count: 2,
                });
                steps.push(Step::Type(word));
            }
            _ => {
                let last = word.chars().last().map(String::from).unwrap_or_default();
                steps.push(Step::GoTo(end));
                steps.push(Step::Keys("backspace".into()));
                steps.push(Step::Type(last));
            }
        }
    }
    steps.extend(revise_code(doc, &source));
    steps
}

/// Revisions inside code blocks, each undone: retype a language, change
/// a block's type and back, delete a whole block and undo.
fn revise_code(doc: &Document, source: &str) -> Vec<Step> {
    let blocks = doc.blocks.iter().filter_map(|b| match &b.kind {
        BlockKind::Verbatim(v) => {
            let line = v.body.text.lines().find(|l| l.trim().len() >= 6)?.trim();
            let lang = v.language()?;
            (source.matches(line).count() == 1).then(|| (line.to_owned(), lang.to_owned(), v))
        }
        _ => None,
    });
    let mut steps = Vec::new();
    for (k, (anchor, lang, v)) in blocks.take(3).enumerate() {
        let at = Target::Text {
            text: anchor.clone(),
            nth: 0,
            end: false,
        };
        steps.push(Step::Say(format!(
            "Code: {}",
            ["language", "type", "delete and undo"][k]
        )));
        steps.push(Step::GoTo(at));
        // Back to the start of the code: Home on its first line, then ←
        // opens the `#+begin_src` line with the caret at its end.
        steps.push(Step::Keys("home".into()));
        let first = v
            .body
            .text
            .lines()
            .position(|l| l.trim() == anchor)
            .unwrap_or(0);
        for _ in 0..first {
            steps.push(Step::Keys("up home".into()));
        }
        steps.push(Step::Keys("left home".into()));
        let word = |n: usize| vec!["right"; n].join(" ");
        match k {
            0 => {
                steps.push(Step::Keys(format!("{} ctrl-shift-right", word(12))));
                steps.push(Step::Type(lang));
                steps.push(Step::Keys("enter".into()));
            }
            1 => {
                steps.push(Step::Keys(format!("{} ctrl-shift-right", word(8))));
                steps.push(Step::Type("example".into()));
                steps.push(Step::Keys("enter left home".into()));
                steps.push(Step::Keys(format!("{} ctrl-shift-right", word(8))));
                steps.push(Step::Type("src".into()));
                steps.push(Step::Keys("enter".into()));
            }
            _ => {
                let lines = v.body.text.lines().count() + 1;
                steps.push(Step::Keys(vec!["shift-down"; lines].join(" ")));
                steps.push(Step::Keys("shift-end backspace ctrl-z".into()));
            }
        }
    }
    steps
}
