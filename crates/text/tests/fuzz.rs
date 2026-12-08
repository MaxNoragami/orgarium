//! Random edits to a note: no panic, blocks where a fresh read puts them, and every block drawable.
use org_model::{BlockKind, Moment};
use org_text::{Dir, Note, Selection, TextEditor, Unit};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use testkit::{Rng, random};

fn ranges(note: &Note) -> Vec<Option<Range<usize>>> {
    (0..=note.doc().blocks.len())
        .map(|i| note.block(i).map(|(_, r)| r))
        .collect()
}

/// Each block's block decorations: where it sits among the lists.
fn placed(note: &Note) -> Vec<Vec<org_text::Deco>> {
    (0..note.doc().blocks.len())
        .map(|i| note.block_decorations(i))
        .collect()
}

/// Why the note disagrees with a note read fresh from its text, or `None`.
fn mismatch(note: &Note) -> Option<String> {
    let text = note.text();
    let fresh = Note::new(text);
    if *note.doc() != *fresh.doc() {
        return Some("blocks differ from a fresh read".into());
    }
    let (mine, theirs) = (ranges(note), ranges(&fresh));
    if mine != theirs {
        return Some(format!("block lines {mine:?}, fresh {theirs:?}"));
    }
    let (mine_at, theirs_at) = (placed(note), placed(&fresh));
    if mine_at != theirs_at {
        return Some(format!(
            "block decorations {mine_at:?}, fresh {theirs_at:?}"
        ));
    }
    let mut end = 0;
    for r in mine.iter().flatten() {
        if r.start < end || r.start > r.end || r.end > text.len() {
            return Some(format!("block at {r:?} after {end}"));
        }
        if !text.is_char_boundary(r.start) || !text.is_char_boundary(r.end) {
            return Some(format!("block at {r:?} splits a character"));
        }
        end = r.end;
    }
    drawn(note)
}

/// Each block's id with what it stands for: the block, the blank lines after it, and where it sits among the lists.
fn identities(note: &Note) -> Vec<(u64, org_model::Block, Vec<org_text::Deco>)> {
    let placed = placed(note);
    let blocks = note.doc().blocks.iter().cloned();
    (note.ids().iter().copied().zip(blocks).zip(placed))
        .map(|((id, b), p)| (id, b, p))
        .collect()
}

/// Why a block that kept its id across an edit is not the block it was, or `None`. The decorations count from the block's start.
fn same_ids_same_blocks(
    kept: &[(u64, org_model::Block, Vec<org_text::Deco>)],
    note: &Note,
) -> Option<String> {
    let local = |d: &[org_text::Deco]| -> Vec<_> {
        d.iter().map(|d| (d.range.len(), d.kind.clone())).collect()
    };
    for (i, (id, block, place)) in identities(note).into_iter().enumerate() {
        let Some((_, was, was_place)) = kept.iter().find(|(old, _, _)| *old == id) else {
            continue;
        };
        if *was != block || local(was_place) != local(&place) {
            return Some(format!("block {i} kept its id but is not the block it was"));
        }
    }
    None
}

/// What the page does with each block: decorations, what it shows opened and closed, offsets mapped.
fn drawn(note: &Note) -> Option<String> {
    let text = note.text();
    for (i, _, lines) in note.blocks() {
        for d in note.decorations(i) {
            if d.range.end > text.len() || text.get(d.range.clone()).is_none() {
                return Some(format!("block {i}: decoration at {:?}", d.range));
            }
        }
        for reveal in [Default::default(), note.reveal_in(lines.clone())] {
            let shown = note.shown(i, &reveal, &|_| "w".into());
            for at in lines.start..=lines.end {
                let to = shown.to_shown(at);
                if to > shown.text.len() || shown.to_source(to) > text.len() {
                    return Some(format!("block {i}: offset {at} shows at {to}"));
                }
            }
        }
    }
    None
}

/// A command the page sends: a replacement, typing at a caret, a heading's state, priority or tags.
fn command(rng: &mut Rng, e: &mut TextEditor, seeds: &[String]) -> String {
    let text = e.text().to_owned();
    let heading = e
        .note
        .blocks()
        .find_map(|(i, b, _)| matches!(b.kind, BlockKind::Heading(_)).then_some(i));
    match (rng.below(8), heading) {
        (0, _) => {
            e.set_selection(Selection::caret(random::boundary(rng, &text)));
            let s = random::insertion(rng, seeds);
            e.type_text(&s);
            format!("type {s:?} at {}", e.sel.head)
        }
        (1, _) => {
            e.set_selection(Selection::caret(random::boundary(rng, &text)));
            e.delete(
                if rng.one_in(2) {
                    Dir::Back
                } else {
                    Dir::Forward
                },
                Unit::Grapheme,
            );
            "delete".into()
        }
        (2, Some(h)) => {
            let now = Moment {
                date: chrono::NaiveDate::from_ymd_opt(2026, 11, 29).unwrap(),
                time: None,
                until: None,
            };
            e.set_todo(h, [None, Some("TODO"), Some("DONE")][rng.below(3)], now);
            format!("set_todo on block {h}")
        }
        (3, Some(h)) => {
            let p = [None, Some(b'A'), Some(12)][rng.below(3)].map(org_model::Priority);
            e.set_priority(h, p);
            format!("set_priority on block {h}")
        }
        (4, Some(h)) => {
            let tags: Vec<String> = ["a", "b"][..rng.below(3)]
                .iter()
                .map(|t| t.to_string())
                .collect();
            e.set_tags(h, &tags);
            format!("set_tags {tags:?} on block {h}")
        }
        (5, _) => {
            let line = ["#+TODO: A B | C\n", "#+TODO: TODO(t) WAIT( | DONE\n", ""][rng.below(3)];
            let first = text.find('\n').map_or(text.len(), |n| n + 1);
            let range = if text.starts_with("#+TODO") {
                0..first
            } else {
                0..0
            };
            e.note.replace(range.clone(), line);
            format!("replace {range:?} with {line:?}")
        }
        _ => {
            let range = random::range(rng, &text);
            let with = random::insertion(rng, seeds);
            e.note.replace(range.clone(), &with);
            format!("replace {range:?} with {with:?}")
        }
    }
}

#[test]
fn random_edits_keep_blocks_in_the_text() {
    let seeds = testkit::seeds();
    let mut rng = Rng::new(4);
    for case in 0..testkit::cases(60, 3000) {
        let start = match rng.below(2) {
            0 => random::document(&mut rng, 20),
            _ => seeds[rng.below(seeds.len())].clone(),
        };
        let mut e = TextEditor::new(start);
        for step in 0..20 {
            let before = e.text().to_owned();
            let done = catch_unwind(AssertUnwindSafe(|| {
                let kept = identities(&e.note);
                let what = command(&mut rng, &mut e, &seeds);
                let why = mismatch(&e.note).or_else(|| same_ids_same_blocks(&kept, &e.note));
                (what.clone(), why.map(|why| format!("{what}: {why}")))
            }));
            let why = match done {
                Err(_) => Some("a command or a check panicked".to_owned()),
                Ok((_, why)) => why,
            };
            if let Some(why) = why {
                panic!("case {case} step {step}: {why}\n  text: {before:?}");
            }
        }
    }
}

#[test]
fn a_todo_line_edit_reaches_distant_headings() {
    let body = "Some text.\n\n".repeat(200);
    let mut note = Note::new(format!("#+TODO: A | B\n{body}* A far\n* C farther\n"));
    let keyword = |note: &Note, n: usize| {
        let mut headings = note.doc().blocks.iter().filter_map(|b| match &b.kind {
            BlockKind::Heading(h) => Some(h.keyword.clone()),
            _ => None,
        });
        headings.nth(n).flatten()
    };
    assert_eq!(keyword(&note, 0).as_deref(), Some("A"));
    note.replace(8..9, "C");
    assert_eq!(
        (keyword(&note, 0), keyword(&note, 1).as_deref()),
        (None, Some("C"))
    );
    assert_eq!(mismatch(&note), None);
}

#[test]
fn a_todo_line_leaving_or_entering_a_source_block_reaches_headings() {
    let src = "#+begin_src org\n#+TODO: A | B\n#+end_src\n* A x\n";
    let mut note = Note::new(src);
    let first = |note: &Note| {
        note.doc().blocks.iter().find_map(|b| match &b.kind {
            BlockKind::Heading(h) => Some(h.keyword.clone()),
            _ => None,
        })
    };
    assert_eq!(
        first(&note),
        Some(None),
        "inside a source block it declares nothing"
    );
    assert_eq!(org_syntax::TodoKeywords::of(note.doc()).open, ["TODO"]);
    note.replace(0..16, "");
    assert_eq!(first(&note), Some(Some("A".into())));
    assert_eq!(org_syntax::TodoKeywords::of(note.doc()).open, ["A"]);
    assert_eq!(mismatch(&note), None);
    note.replace(0..0, "#+begin_src org\n");
    assert_eq!(first(&note), Some(None));
    assert_eq!(mismatch(&note), None);
}

/// The keyword of every heading in `note`.
fn keywords(note: &Note) -> Vec<Option<String>> {
    note.doc()
        .blocks
        .iter()
        .filter_map(|b| match &b.kind {
            BlockKind::Heading(h) => Some(h.keyword.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn closing_a_dynamic_block_around_a_todo_line_reads_as_a_fresh_note() {
    let src = "* A before\n#+begin: x\n#+begin_src org\n#+TODO: A | B\n#+end_src\n#+end:\n* A x\n";
    let mut note = Note::new(src);
    assert_eq!(
        keywords(&note),
        [None, None],
        "inside a source block it declares nothing"
    );
    let end_src = src.find("#+end_src\n").unwrap();
    note.replace(end_src..end_src + 10, "");
    assert_eq!(mismatch(&note), None);
    let begin_src = note.text().find("#+begin_src org\n").unwrap();
    note.replace(begin_src..begin_src + 16, "");
    assert_eq!(keywords(&note), [Some("A".into()), Some("A".into())]);
    assert_eq!(mismatch(&note), None);
    let end = note.text().find("#+end:\n").unwrap();
    note.replace(end..end + 7, "");
    assert_eq!(mismatch(&note), None);
    note.replace(end..end, "#+end:\n");
    assert_eq!(keywords(&note), [Some("A".into()), Some("A".into())]);
    assert_eq!(mismatch(&note), None);
}

#[test]
fn deleting_only_end_src_keeps_headings_as_a_fresh_note_reads_them() {
    for src in [
        "#+TODO: A | B\n* A one\n#+begin_src org\nx\n#+end_src\n* A two\n* B three\n",
        "* A one\n#+begin_src org\n#+TODO: A | B\n#+end_src\n* A two\n* TODO three\n",
    ] {
        let mut note = Note::new(src);
        let at = src.find("#+end_src\n").unwrap();
        note.replace(at..at + 10, "");
        assert_eq!(
            keywords(&note),
            keywords(&Note::new(note.text())),
            "{src:?}"
        );
        assert_eq!(mismatch(&note), None, "{src:?}");
    }
}
