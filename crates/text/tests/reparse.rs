//! Random edits of the fixed examples, read again in part, give the same blocks as reading the whole note.
use org_text::Note;
use std::ops::Range;
use testkit::Rng;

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

const FENCES: [(&str, &str); 6] = [
    ("#+begin_src\n", "#+end_src\n"),
    ("#+begin_example\n", "#+end_example\n"),
    ("#+begin: x\n", "#+end:\n"),
    ("#+begin_quote\n", "#+end_quote\n"),
    (":LOGBOOK:\n", ":END:\n"),
    ("\\begin{x}\n", "\\end{x}\n"),
];

/// Two edits: an opener put at a line's start, half the time right above a heading, then its closer some lines below.
fn fence(rng: &mut Rng, text: &str) -> Option<[(Range<usize>, String); 2]> {
    let starts = std::iter::once(0).chain(text.match_indices('\n').map(|(n, _)| n + 1));
    let above_heading = rng.below(2) == 0;
    let lines: Vec<usize> = starts
        .filter(|&at| !above_heading || text[at..].starts_with(['*']))
        .collect();
    let start = *lines.get(rng.below(lines.len()))?;
    let (open, close) = FENCES[rng.below(FENCES.len())];
    let moved = format!("{}{open}{}", &text[..start], &text[start..]);
    let mut below = start + open.len();
    for _ in 0..1 + rng.below(3) {
        below = moved[below..]
            .find('\n')
            .map_or(moved.len(), |n| below + n + 1);
    }
    Some([
        (start..start, open.to_owned()),
        (below..below, close.to_owned()),
    ])
}

fn assert_same(note: &Note, history: &[(Range<usize>, String)]) {
    let full = Note::new(note.text());
    let ranges = |n: &Note| n.blocks().map(|(_, _, r)| r).collect::<Vec<_>>();
    let ctx = || format!("after edits {history:?}\ntext {:?}", note.text());
    assert_eq!(note.doc(), full.doc(), "{}", ctx());
    assert_eq!(ranges(note), ranges(&full), "{}", ctx());
    let placed = |n: &Note| {
        let blocks = 0..n.doc().blocks.len();
        blocks.map(|i| n.block_decorations(i)).collect::<Vec<_>>()
    };
    assert_eq!(placed(note), placed(&full), "nesting {}", ctx());
    assert_eq!(note.ids().len(), note.doc().blocks.len(), "{}", ctx());
}

#[test]
fn random_edits_read_as_the_whole_note_reads() {
    for (n, base) in testkit::fixed().iter().enumerate() {
        for seed in 0..testkit::cases(8, 400) as u64 {
            let mut rng = Rng::new(seed * 7919 + n as u64 + 1);
            let mut note = Note::new(base.text.as_str());
            let mut history = Vec::new();
            for _ in 0..40 {
                let edits = match fence(&mut rng, note.text()).filter(|_| rng.below(5) == 0) {
                    Some(two) => two.to_vec(),
                    None => vec![edit(&mut rng, note.text())],
                };
                for (range, with) in edits {
                    history.push((range.clone(), with.clone()));
                    note.replace(range, &with);
                    assert_same(&note, &history);
                }
            }
        }
    }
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

/// A keyword that an edit takes into the settings block or out of it is set otherwise, so it is no longer the same block for whoever drew it.
#[test]
fn keywords_that_join_or_leave_the_settings_get_new_ids() {
    let text = "#+title: T\nText\n#+a: 1\n#+b: 2\n#+c: 3\n#+d: 4\n\nBody\n";
    let mut note = Note::new(text);
    let before = note.ids().to_vec();
    let at = text.find("Text").unwrap();
    note.replace(at..at + 5, "");
    assert_same(&note, &[]);
    let after = note.ids().to_vec();
    assert_eq!(after[0], before[0], "the title stays in the settings");
    for (k, id) in after.iter().enumerate().take(5).skip(1) {
        assert!(!before.contains(id), "keyword {k} joins the settings");
    }
    assert_eq!(after[5], before[6], "the body is where it was");
    note.replace(at..at, "Text\n");
    assert_same(&note, &[]);
    for (k, id) in note.ids().iter().enumerate().take(6).skip(2) {
        assert!(!after.contains(id), "keyword {k} leaves them");
    }
}

/// A `#+title:` line that becomes the page title, or stops being it, is set otherwise; one prepended above the page title takes its place, and the old one becomes a title row.
#[test]
fn a_title_line_that_becomes_or_stops_being_the_page_title_gets_a_new_id() {
    let text = "#+title: A\n#+author: x\n#+a: 1\n#+b: 2\n#+title: B\n\nBody\n";
    let mut note = Note::new(text);
    let before = note.ids().to_vec();
    note.replace(2..7, "subtitle");
    assert_same(&note, &[]);
    assert!(
        !before.contains(&note.ids()[4]),
        "the second title is the page title now"
    );
    assert_eq!(note.ids()[2..4], before[2..4]);

    let mut note = Note::new("#+title: A\n#+author: me\n\nBody\n");
    let before = note.ids().to_vec();
    note.replace(0..0, "#+title: B\n");
    assert_same(&note, &[]);
    assert!(!before.contains(&note.ids()[1]), "A is a title row now");
    assert_eq!(note.ids()[2], before[1], "the author is where it was");
}

/// Where each block sits among the lists, as its block decorations say.
fn placed(note: &Note) -> Vec<Vec<org_text::DecoKind>> {
    (0..note.doc().blocks.len())
        .map(|i| {
            note.block_decorations(i)
                .into_iter()
                .map(|d| d.kind)
                .collect()
        })
        .collect()
}

/// An opener right above a heading looks past it, so closing it below rereads the opener.
#[test]
fn closing_an_opener_above_a_heading_reads_it_again() {
    let cases = [
        ("#+begin_src\n", "#+end_src\n"),
        ("#+BEGIN_EXAMPLE\n", "#+END_EXAMPLE\n"),
        ("  #+begin_verse\n", "#+end_verse\n"),
        ("#+begin: test\n", "#+end:\n"),
        ("#+begin_quote\n", "#+end_quote\n"),
        ("#+begin_center\n", "#+end_center\n"),
        (":PROPERTIES:\n", ":END:\n"),
        (":LOGBOOK:\n", ":END:\n"),
        ("\\begin{equation}\n", "\\end{equation}\n"),
        ("[fn:1] note\n", "more\n"),
        ("- item\n", "  more\n"),
    ];
    for (open, close) in cases {
        for before in ["", "* Top\n", "* Top\nText\n\n"] {
            let text = format!("{before}{open}* H\nx\n");
            let at = text.len() - 2;
            let mut note = Note::new(text.as_str());
            note.replace(at..at, close);
            assert_same(&note, &[(at..at, close.to_owned())]);
            note.replace(at..at + close.len(), "");
            assert_same(&note, &[(at..at + close.len(), String::new())]);
        }
    }
}

/// An opener with no closer far above an edit in a list makes the edit read again from the opener.
#[test]
fn closing_an_opener_far_above_in_a_list_reads_it_again() {
    let items: String = (0..30).map(|n| format!("- item {n}\n")).collect();
    for (open, close) in [
        ("#+begin_src\n", "#+end_src\n"),
        ("#+begin_quote\n", "#+end_quote\n"),
        ("#+begin: x\n", "#+end:\n"),
        (":LOGBOOK:\n", ":END:\n"),
        ("\\begin{x}\n", "\\end{x}\n"),
    ] {
        let text = format!("* H\n{items}{open}{items}{items}");
        let at = text.len() - items.len() / 2;
        let at = text[..at].rfind('\n').unwrap() + 1;
        let mut note = Note::new(text.as_str());
        note.replace(at..at, close);
        assert_same(&note, &[(at..at, close.to_owned())]);
        note.replace(at..at + close.len(), "");
        assert_same(&note, &[(at..at + close.len(), String::new())]);
    }
}

/// An edit inside a quote reads the quote again from its opener.
#[test]
fn an_edit_inside_a_quote_reads_from_the_opener() {
    let items: String = (0..20).map(|n| format!("- item {n}\n")).collect();
    let text = format!("{items}#+begin_quote\n{items}#+end_quote\n{items}");
    let at = text.find("#+end_quote").unwrap() - 3;
    for with in ["x", "\n#+end_quote\n", "\n* H\n"] {
        let mut note = Note::new(text.as_str());
        note.replace(at..at, with);
        assert_same(&note, &[(at..at, with.to_owned())]);
    }
}

/// An edit: the text to find, the text that starts there, and what to write over it.
type Step = (&'static str, &'static str, &'static str);

/// Each block's id with what it stands for: the block and where it sits among the lists.
fn identities(note: &Note) -> Vec<(u64, org_model::Block, Vec<org_text::DecoKind>)> {
    let blocks = note.doc().blocks.iter().cloned();
    (note.ids().iter().copied().zip(blocks).zip(placed(note)))
        .map(|((id, b), p)| (id, b, p))
        .collect()
}

/// Write `with` over `range`: the note reads as the whole note reads, and a block that kept its id is the block it was, where it was among the lists.
fn apply(
    note: &mut Note,
    range: Range<usize>,
    with: &str,
    history: &mut Vec<(Range<usize>, String)>,
) {
    let kept = identities(note);
    history.push((range.clone(), with.to_owned()));
    note.replace(range, with);
    assert_same(note, history);
    for (id, block, place) in identities(note) {
        if let Some((_, was, was_place)) = kept.iter().find(|k| k.0 == id) {
            assert!(
                *was == block && *was_place == place,
                "a block kept its id but is not the block it was, after edits {history:?}"
            );
        }
    }
}

/// Each step in turn on `text`, then each undone, back to `text`.
fn edits_read_as_the_whole_note_reads(text: &str, steps: &[Step]) {
    let mut note = Note::new(text);
    let (mut history, mut undo) = (Vec::new(), Vec::new());
    for (find, old, with) in steps {
        let at =
            (note.text().find(find)).unwrap_or_else(|| panic!("{find:?} in {:?}", note.text()));
        let range = at..at + old.len();
        assert_eq!(&note.text()[range.clone()], *old);
        apply(&mut note, range, with, &mut history);
        undo.push((at..at + with.len(), *old));
    }
    for (range, old) in undo.into_iter().rev() {
        apply(&mut note, range, old, &mut history);
    }
    assert_eq!(note.text(), text);
}

/// Edits within lines and across them: CRLF lines, a heading deleted, two paragraphs merged, a property drawer coming and going under a heading and a planning line, a line turned into an opener, and items whose list ends or changes depth.
fn line_edits() -> Vec<(&'static str, Vec<Step>)> {
    let crlf = "* H\r\nText\r\n\r\n- a\r\n  - b\r\n\r\nMore\r\n";
    let planned = "* H\nSCHEDULED: <2026-11-28 Sat>\n:PROPERTIES:\n:ID: x\n:END:\nText\n";
    let opener = "* H\n- a\n- b\nline\nText\n#+end_src\n\n- c\n";
    let drawer = "* H\nText\n:PROPERTIES:\n:ID: x\n:END:\n";
    let late = "* H\nSCHEDULED: <2026-11-28 Sat>\nText\n:PROPERTIES:\n:ID: x\n:END:\n";
    let lists = "- a\n  - b\n  - c\n\nPara\n- d\n  - e\n";
    vec![
        (crlf, vec![("Text", "Text", "Tex x")]),
        (crlf, vec![("\r\n\r\n- a", "\r\n\r\n- a", "\r\n- a")]),
        (crlf, vec![("  - b\r\n", "  - b\r\n", "")]),
        ("* A\nText\n* B\nMore\n* C\n", vec![("* B\n", "* B\n", "")]),
        ("* A\n** B\n- x\n", vec![("** B\n", "** B\n", "")]),
        ("One\n\nTwo\n", vec![("\n\nTwo", "\n\n", "\n")]),
        ("- a\n\n\n- b\n", vec![("\n\n\n- b", "\n\n\n", "\n\n")]),
        (
            planned,
            vec![(":PROPERTIES:", ":PROPERTIES:\n:ID: x\n:END:\n", "")],
        ),
        (planned, vec![(":END:", ":END:\n", "")]),
        (
            planned,
            vec![("SCHEDULED", "SCHEDULED: <2026-11-28 Sat>\n", "")],
        ),
        (drawer, vec![("Text", "Text\n", "")]),
        (late, vec![("Text", "Text\n", "")]),
        (opener, vec![("line", "line", "#+begin_src")]),
        (opener, vec![("line", "line", ":LOGBOOK:")]),
        // A second blank line above an item's text ends the list, for the text below too.
        ("- a\n\n  t1\n\n  t2\n- b\n", vec![("\n  t1", "", "\n")]),
        (
            lists,
            vec![
                ("", "", "x"),
                ("", "", "  "),
                ("  - b", "", "- z\n"),
                ("\n\nPara", "\n", ""),
                ("- d", "", "  "),
            ],
        ),
    ]
}

/// Edits of the TODO words and of the fences around them, which change how headings read.
fn todo_line_edits() -> Vec<(&'static str, Vec<Step>)> {
    let dynamic =
        "* A before\n#+begin: x\n#+begin_src org\n#+TODO: A | B\n#+end_src\n#+end:\n* A x\n";
    let end_src = ("#+end_src\n", "#+end_src\n", "");
    vec![
        (
            "* NEXT a\n\nText\n#+TODO: TODO | DONE\n",
            vec![(": TODO", ": TODO", ": NEXT")],
        ),
        (
            "#+begin_src org\n#+TODO: A | B\n#+end_src\n* A x\n",
            vec![("#+begin_src", "#+begin_src org\n", "")],
        ),
        (
            dynamic,
            vec![
                end_src,
                ("#+begin_src", "#+begin_src org\n", ""),
                ("#+end:\n", "#+end:\n", ""),
            ],
        ),
        (
            "#+TODO: A | B\n* A one\n#+begin_src org\nx\n#+end_src\n* A two\n* B three\n",
            vec![end_src],
        ),
        (
            "* A one\n#+begin_src org\n#+TODO: A | B\n#+end_src\n* A two\n* TODO three\n",
            vec![end_src],
        ),
    ]
}

#[test]
fn directed_edits_read_as_the_whole_note_reads() {
    for (text, steps) in line_edits().into_iter().chain(todo_line_edits()) {
        edits_read_as_the_whole_note_reads(text, &steps);
    }
    let body = "Some text.\n\n".repeat(200);
    let far = format!("#+TODO: A | B\n{body}* A far\n* C farther\n");
    edits_read_as_the_whole_note_reads(&far, &[("A | B", "A", "C")]);
}
