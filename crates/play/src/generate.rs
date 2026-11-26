//! Turn a note into a playbook: type it from scratch the way a person
//! would, then go back and edit it.
use crate::human::{self, Habits, Pending, Rng};
use crate::{Step, Target};
use folio_doc::{BlockKind, Document, ListItem, PlanningKind, Rich};

/// A generated playbook and the blocks it could only type as raw text,
/// because the editor has no way to create them yet.
pub struct Script {
    pub steps: Vec<Step>,
    pub raw: Vec<String>,
}

fn columns(indent: &str) -> usize {
    indent
        .chars()
        .fold(0, |w, c| if c == '\t' { (w / 8 + 1) * 8 } else { w + 1 })
}

/// A person typing, when the script is written with habits.
struct Typist<'a> {
    person: Option<(&'a mut Rng, Habits)>,
    pending: Vec<Pending>,
    /// The note's visible text, for unique anchors.
    plain: String,
}

impl Typist<'_> {
    /// A person's choice between ways of doing the same thing; a clean
    /// script always takes the first.
    fn chance(&mut self, p: f64) -> bool {
        self.person.as_mut().is_some_and(|(rng, _)| rng.chance(p))
    }

    /// Type `text`, turning line breaks into Shift+Enter.
    fn lines(&mut self, steps: &mut Vec<Step>, text: &str) {
        for (n, line) in text.split('\n').enumerate() {
            if n > 0 {
                steps.push(Step::Keys("shift-enter".into()));
            }
            if line.is_empty() {
                continue;
            }
            match &mut self.person {
                Some((rng, h)) => {
                    let late = human::type_text(line, &self.plain, rng, h, steps);
                    self.pending.extend(late);
                }
                None => steps.push(Step::Type(line.into())),
            }
        }
    }
}

fn org(r: &Rich) -> String {
    let mut r = r.clone();
    r.forget_sources();
    folio_org::write_inline(&r)
}

/// A block as one line of Org, e.g. `DEADLINE: <2025-05-28 Wed 23:00>`.
fn org_line(kind: &BlockKind) -> String {
    let doc = Document {
        blocks: vec![folio_doc::Block::new(kind.clone())],
        ..Document::default()
    };
    folio_org::write(&doc).trim_end().to_owned()
}

#[derive(PartialEq)]
enum Prev {
    /// An empty block is ready to type into.
    Ready,
    Item(usize),
    Other,
}

/// Steps that write `doc` from an empty note, typing cleanly.
pub fn write(doc: &Document) -> Script {
    write_with(doc, None)
}

/// Steps of a person with `habits` writing `doc`: typos fixed at once or
/// in a review at the end, skipped words added in the review. Same seed,
/// same steps.
pub fn write_human(doc: &Document, seed: u64, habits: Habits) -> Script {
    let mut rng = Rng::new(seed);
    write_with(doc, Some((&mut rng, habits)))
}

fn write_with(doc: &Document, person: Option<(&mut Rng, Habits)>) -> Script {
    let plain = doc
        .blocks
        .iter()
        .filter_map(|b| match &b.kind {
            BlockKind::Heading(h) => Some(h.title.text.as_str()),
            BlockKind::Paragraph(p) => Some(p.text.text.as_str()),
            BlockKind::ListItem(i) => Some(i.text.text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut typist = Typist {
        person,
        pending: Vec::new(),
        plain,
    };
    let mut steps = vec![Step::Say("Writing the note".into())];
    let mut raw = Vec::new();
    let mut prev = Prev::Ready;
    let mut quote_next = false;
    let blocks = &doc.blocks;
    for (i, b) in blocks.iter().enumerate() {
        // Leave the previous block for a fresh one.
        let next = |steps: &mut Vec<Step>, prev: &Prev| match prev {
            Prev::Ready => {}
            Prev::Item(depth) if !matches!(b.kind, BlockKind::ListItem(_)) => {
                // Enter on empty items outdents, then leaves the list.
                for _ in 0..=depth + 1 {
                    steps.push(Step::Keys("enter".into()));
                }
            }
            _ => steps.push(Step::Keys("enter".into())),
        };
        match &b.kind {
            BlockKind::Heading(h) => {
                next(&mut steps, &prev);
                // People type the keyword and priority in any case, and the
                // priority with or without its `#`.
                let mut line = format!("{} ", "*".repeat(h.level));
                if let Some(k) = &h.keyword {
                    let k = if typist.chance(0.4) {
                        k.to_lowercase()
                    } else {
                        k.clone()
                    };
                    line.push_str(&format!("{k} "));
                }
                if let Some(p) = h.priority {
                    let p = if typist.chance(0.4) {
                        p.to_ascii_lowercase()
                    } else {
                        p
                    };
                    let hash = if typist.chance(0.3) { "" } else { "#" };
                    line.push_str(&format!("[{hash}{p}] "));
                }
                steps.push(Step::Type(line));
                typist.lines(&mut steps, &org(&h.title));
                prev = Prev::Other;
                if !h.tags.is_empty() {
                    // Typed as Org; they become tags when the line is left.
                    let tags = format!(" :{}:", h.tags.join(":"));
                    if typist.chance(0.3) {
                        // Remembered on the next line: back up, add, return.
                        steps.push(Step::Keys("enter up end".into()));
                        steps.push(Step::Type(tags));
                        steps.push(Step::Keys("down".into()));
                        prev = Prev::Ready;
                    } else {
                        steps.push(Step::Type(tags));
                    }
                }
            }
            BlockKind::Planning(p) => {
                // Typed as Org under the heading. CLOSED comes from
                // marking the heading done, so it is left out.
                let mut p = p.clone();
                p.items.retain(|it| it.kind != PlanningKind::Closed);
                // Sometimes with the date picker, when it can say it all.
                let today = chrono::Local::now().date_naive();
                let picked: Option<Vec<Vec<Step>>> = p
                    .items
                    .iter()
                    .map(|it| crate::picking::by_picker(it, today))
                    .collect();
                match picked {
                    Some(picked) if !p.items.is_empty() && typist.chance(0.5) => {
                        // The keys set a heading's dates from its own line.
                        let below = prev == Prev::Ready;
                        if below {
                            steps.push(Step::Keys("up".into()));
                        }
                        steps.extend(picked.into_iter().flatten());
                        if below {
                            steps.push(Step::Keys("down".into()));
                        }
                    }
                    _ if !p.items.is_empty() => {
                        let line = org_line(&BlockKind::Planning(p));
                        next(&mut steps, &prev);
                        steps.push(Step::Type(line));
                        prev = Prev::Other;
                    }
                    _ => {}
                }
            }
            BlockKind::Paragraph(p) => {
                next(&mut steps, &prev);
                let text = org(&p.text);
                if std::mem::take(&mut quote_next) {
                    steps.push(Step::Type("> ".into()));
                }
                typist.lines(&mut steps, &text);
                prev = Prev::Other;
            }
            BlockKind::ListItem(item) => {
                let depth = columns(&item.indent) / 2;
                match prev {
                    Prev::Item(was) => {
                        steps.push(Step::Keys("enter".into()));
                        let shift = if depth > was { "tab" } else { "shift-tab" };
                        for _ in 0..depth.abs_diff(was) {
                            steps.push(Step::Keys(shift.into()));
                        }
                    }
                    _ => {
                        next(&mut steps, &prev);
                        steps.push(Step::Type(first_marker(item)));
                    }
                }
                if matches!(prev, Prev::Item(_))
                    && item.checkbox().is_some()
                    && !previous_had_checkbox(blocks, i)
                {
                    steps.push(Step::Type("[ ] ".into()));
                }
                typist.lines(&mut steps, &org(&item.text));
                // A new item starts unchecked; tick it with the keyboard.
                if matches!(prev, Prev::Item(_))
                    && previous_had_checkbox(blocks, i)
                    && item.checkbox() == Some('X')
                {
                    steps.push(Step::Keys("alt-x".into()));
                }
                prev = Prev::Item(depth);
            }
            BlockKind::Begin(f) if f.kind() == "quote" => {
                next(&mut steps, &prev);
                quote_next = true;
                prev = Prev::Ready;
            }
            BlockKind::Verbatim(v) => {
                // The opening line and Enter make the block; its lines are
                // typed as they are; Down leaves it.
                next(&mut steps, &prev);
                steps.push(Step::Type(v.open.clone()));
                steps.push(Step::Keys("enter".into()));
                let mut indent = String::new();
                for (n, line) in v.body.text.split('\n').enumerate() {
                    if n > 0 {
                        steps.push(Step::Keys("enter".into()));
                    }
                    // Enter keeps the last line's indentation: take it off
                    // or add to it, as a person would.
                    let own: String = line
                        .chars()
                        .take_while(|c| *c == ' ' || *c == '\t')
                        .collect();
                    if n > 0 && !indent.is_empty() {
                        let back = indent.chars().count();
                        steps.push(Step::Keys(vec!["backspace"; back].join(" ")));
                    }
                    if !line.is_empty() {
                        steps.push(Step::Type(line.into()));
                    }
                    indent = own;
                }
                steps.push(Step::Keys("down".into()));
                prev = Prev::Ready;
            }
            BlockKind::End(f) if f.kind() == "quote" => {
                // Enter makes an empty line in the quote; Enter again leaves.
                steps.push(Step::Keys("enter enter".into()));
                prev = Prev::Ready;
            }
            _ => {
                next(&mut steps, &prev);
                let mut one = b.clone();
                one.trailing.clear();
                let source = folio_org::write(&Document {
                    blocks: vec![one],
                    final_newline: true,
                    ..Document::default()
                });
                let kind = format!("{:?}", b.kind)
                    .split('(')
                    .next()
                    .unwrap_or("")
                    .to_owned();
                raw.push(kind);
                let lines: Vec<&str> = source.trim_end().split('\n').collect();
                for (n, line) in lines.iter().enumerate() {
                    if n > 0 {
                        steps.push(Step::Keys("enter".into()));
                        // Enter after a list line makes another item; Enter
                        // on the empty item leaves the list.
                        if is_item(lines[n - 1]) && !is_item(line) {
                            steps.push(Step::Keys("enter".into()));
                        }
                    }
                    // Enter after an item already began the next one.
                    let typed = match n {
                        0 => line,
                        _ if is_item(lines[n - 1]) && is_item(line) => line
                            .trim_start()
                            .split_once(' ')
                            .map_or(*line, |(_, rest)| rest),
                        _ => line,
                    };
                    if !typed.is_empty() {
                        steps.push(Step::Type(typed.into()));
                    }
                }
                prev = Prev::Other;
            }
        }
    }
    if let Some((rng, h)) = &mut typist.person
        && !typist.pending.is_empty()
    {
        // Back to front: the text after each fix, which finds its place,
        // is already corrected by then.
        steps.push(Step::Say("Reviewing".into()));
        for p in std::mem::take(&mut typist.pending).iter().rev() {
            steps.extend(human::fix(p, rng, h));
        }
    }
    Script { steps, raw }
}

fn first_marker(item: &ListItem) -> String {
    // As written: a list that starts at 3 is typed `3. `.
    let bullet = item.bullet();
    match item.checkbox() {
        Some(c) => format!("{bullet} [{c}] "),
        None => format!("{bullet} "),
    }
}

fn previous_had_checkbox(blocks: &[folio_doc::Block], i: usize) -> bool {
    blocks[..i].iter().rev().find_map(|b| match &b.kind {
        BlockKind::ListItem(x) => Some(x.checkbox().is_some()),
        _ => None,
    }) == Some(true)
}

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
    let source = folio_org::write(doc);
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
    steps
}

/// A line that typing turns into a list item.
fn is_item(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("- ") || t.starts_with("+ ") || {
        let digits = t.chars().take_while(char::is_ascii_digit).count();
        digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") "))
    }
}
