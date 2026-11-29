//! Reading again only what an edit touches gives the same blocks as
//! reading the whole note, over many random edits.
use org_text::Note;
use std::ops::Range;

const NOTES: [&str; 6] = [
    "#+title: Trip\n#+author: me\n\n* TODO [#A] Pack :travel:\nDEADLINE: <2026-12-04 Fri>\n:PROPERTIES:\n:ID: abc\n:END:\nMeet at the *boathouse*\non <2026-11-28 Sat>.\n\n- [ ] paddles\n- rope\n  that is long\n\n#+begin_quote\nNot all who wander.\n\n- in a quote\n#+end_quote\n\n** Code\n#+begin_src python\nprint(\"hi\")\n* not a heading\n#+end_src\n| a | b |\n|---+---|\n#+TBLFM: $2=$1\n",
    "\n\n# a comment\n# more\n:PROPERTIES:\n:CATEGORY: x\n:END:\n#+TODO: NEXT WAIT | DONE\n* NEXT First\n* WAIT Second\nCLOSED: [2026-11-01 Sun]\n\n\n* Third\n[fn:1] A note\nthat runs on.\n\n: fixed\n: width\n-----\n",
    "* A\n#+begin_center\n* inside\n#+end_center\n#+begin_quote\n#+begin_quote\nnested\n#+end_quote\n#+end_quote\n\n* B\n\\begin{equation}\nx\n\\end{equation}\n#+begin: clocktable\n| x |\n#+end:\nCLOCK: [2026-11-01 Sun 10:00]\n%%(diary)\n1. one\n2) two\n   more\n",
    "Plain text with no heading\nand a second line\n\n- item\n- [X] done\n\n#+begin_example\nexample\n#+end_example",
    "",
    "* Ünïcödé ✓ heading :tag:\nπ ≈ 3.14 — text\n#+begin_verse\nverse 🌊\n#+end_verse\n\n\n",
];

const SNIPPETS: [&str; 24] = [
    "\n#+begin_src\n",
    "#+end_src",
    "\n#+begin_quote\n",
    "#+end_quote\n",
    "* ",
    "\n** H\n",
    "- ",
    "\n- item\n",
    "\n\n",
    "\n",
    ":PROPERTIES:\n",
    ":END:",
    "#+TODO: A | B\n",
    "\n#+TODO: NEXT\n",
    "|",
    "| x | y |\n",
    "é",
    "🌊",
    "SCHEDULED: <2026-11-28 Sat>",
    "# ",
    "  ",
    "x",
    "[fn:2] ",
    "TODO ",
];

/// A small xorshift generator, so runs repeat exactly.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// A random place in `text`: often a line's start or end, where Org is read.
fn place(rng: &mut Rng, text: &str) -> usize {
    let mut at = rng.below(text.len() + 1);
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    match rng.below(3) {
        0 => text[..at].rfind('\n').map_or(0, |n| n + 1),
        1 => text[at..].find('\n').map_or(text.len(), |n| at + n),
        _ => at,
    }
}

fn edit(rng: &mut Rng, text: &str) -> (Range<usize>, String) {
    let start = place(rng, text);
    let mut end = (start + rng.below(24)).min(text.len());
    while !text.is_char_boundary(end) {
        end += 1;
    }
    let snippet = SNIPPETS[rng.below(SNIPPETS.len())].to_owned();
    match rng.below(4) {
        0 if text.len() > 40 => (start..end, String::new()),
        1 => (start..end, snippet),
        _ => (start..start, snippet),
    }
}

fn assert_same(note: &Note, history: &[(Range<usize>, String)]) {
    let full = Note::new(note.text());
    let ranges = |n: &Note| n.blocks().map(|(_, _, r)| r).collect::<Vec<_>>();
    let ctx = || format!("after edits {history:?}\ntext {:?}", note.text());
    assert_eq!(note.doc(), full.doc(), "{}", ctx());
    assert_eq!(ranges(note), ranges(&full), "{}", ctx());
    assert_eq!(note.ids().len(), note.doc().blocks.len(), "{}", ctx());
}

#[test]
fn random_edits_read_as_the_whole_note_reads() {
    for (n, base) in NOTES.iter().enumerate() {
        for seed in 0..12u64 {
            let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (seed * 7919 + n as u64 + 1));
            let mut note = Note::new(*base);
            let mut history = Vec::new();
            for _ in 0..40 {
                let (range, with) = edit(&mut rng, note.text());
                history.push((range.clone(), with.clone()));
                note.replace(range, &with);
                assert_same(&note, &history);
            }
        }
    }
}

#[test]
fn an_edit_that_changes_the_todo_words_reads_the_headings_again() {
    let text = "* NEXT a\n\nText\n#+TODO: TODO | DONE\n";
    let at = text.find(": TODO").unwrap() + 2;
    let mut note = Note::new(text);
    note.replace(at..at + 4, "NEXT");
    assert_same(&note, &[]);
    let first = &note.doc().blocks[0];
    assert!(
        matches!(&first.kind, org_model::BlockKind::Heading(h) if h.keyword.as_deref() == Some("NEXT"))
    );
}

#[test]
fn blocks_an_edit_leaves_alone_keep_their_ids() {
    let mut note = Note::new("* A\nText\n* B\nMore\n* C\n");
    let before = note.ids().to_vec();
    note.replace(14..14, "x");
    let after = note.ids();
    assert_eq!(after[..3], before[..3]);
    assert_ne!(after[3], before[3], "the edited paragraph");
    assert_eq!(after[4], before[4]);
}
