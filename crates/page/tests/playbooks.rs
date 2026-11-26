//! Playbooks: write and revise notes through the real event path.
use folio_page::{
    PageView,
    play::{Player, Tick},
};
use gpui::{Entity, Focusable, TestAppContext, TestDispatcher, VisualTestContext, px, size};

fn app() -> TestAppContext {
    let text = gpui_platform::current_platform(true).text_system();
    TestAppContext::build_with_text_system(TestDispatcher::new(11), None, text)
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    org: &str,
) -> (Entity<PageView>, &'a mut VisualTestContext) {
    cx.update(folio_page::init);
    let doc = folio_org::parse(org);
    let (view, vcx) = cx.add_window_view(|_, cx| PageView::new(doc, cx));
    vcx.simulate_resize(size(px(900.), px(800.)));
    vcx.update(|window, cx| window.focus(&view.focus_handle(cx), cx));
    vcx.run_until_parked();
    (view, vcx)
}

fn play(
    view: &Entity<PageView>,
    cx: &mut VisualTestContext,
    steps: Vec<folio_play::Step>,
) -> Player {
    let mut player = Player::new(steps);
    loop {
        let tick = cx.update(|window, cx| player.tick(view, window, cx));
        cx.run_until_parked();
        if let Tick::Done = tick {
            return player;
        }
    }
}

#[test]
fn headings_playbook() {
    let steps = folio_play::parse(include_str!("playbooks/headings.play")).unwrap();
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    let player = play(&view, cx, steps);
    let org = view.read_with(cx, |v, _| v.editor.org());
    assert!(
        player.failures.is_empty(),
        "{}\n\nfinal note:\n{org}",
        player.failures.join("\n---\n")
    );
}

#[test]
fn writing_playbook() {
    let steps = folio_play::parse(include_str!("playbooks/writing.play")).unwrap();
    let mut cx = app();
    let (view, cx) = open(&mut cx, "");
    let player = play(&view, cx, steps);
    let org = view.read_with(cx, |v, _| v.editor.org());
    assert!(
        player.failures.is_empty(),
        "{}\n\nfinal note:\n{org}",
        player.failures.join("\n---\n")
    );
}

/// Notes from the corpus to write from scratch and revise. Read at test
/// time from `FOLIO_CORPUS` folders (default `~/notes:~/uni`), never stored.
const NOTES: [&str; 6] = [
    "zettel/philosophy/kant_synthesis.org",
    "zettel/philosophy/worldview.org",
    "zettel/oop/oop.org",
    "archive/uni_sem3.org",
    "zettel/db/20250123114824-database_design.org",
    "aa_labs/lab1/lab1.org",
];

fn corpus_note(rel: &str) -> Option<String> {
    let roots = std::env::var("FOLIO_CORPUS").unwrap_or_else(|_| {
        let home = std::env::var("HOME").unwrap_or_default();
        format!("{home}/notes:{home}/uni")
    });
    roots
        .split(':')
        .find_map(|r| std::fs::read_to_string(std::path::Path::new(r).join(rel)).ok())
}

#[test]
fn write_and_revise_real_notes() {
    let mut report = String::new();
    let mut problems = 0;
    for rel in NOTES {
        let Some(src) = corpus_note(rel) else {
            continue;
        };
        let original = folio_org::parse(&src);
        let script = folio_play::generate::write(&original);
        let mut steps = script.steps;
        steps.extend(folio_play::generate::revise(&original, 16));
        let mut cx = app();
        let (view, cx) = open(&mut cx, "");
        let player = play(&view, cx, steps);
        let got = view.read_with(cx, |v, _| v.editor.doc.clone());
        let diffs = folio_play::compare::diff(&original, &got);
        let mut kinds = std::collections::BTreeMap::<String, usize>::new();
        for d in &diffs {
            *kinds
                .entry(d.kind.clone().unwrap_or_else(|| "extra".into()))
                .or_default() += 1;
        }
        report.push_str(&format!(
            "\n== {rel}: {} blocks, {} differ {kinds:?}, {} player failures\n",
            original.blocks.len(),
            diffs.len(),
            player.failures.len()
        ));
        for d in diffs.iter().take(10) {
            report.push_str(&format!(
                "  [{}] expected {:?}\n        got      {:?}\n",
                d.kind.as_deref().unwrap_or("-"),
                d.expected,
                d.got
            ));
        }
        for f in player.failures.iter().take(5) {
            report.push_str(&format!("  player: {}\n", f.lines().next().unwrap_or("")));
        }
        problems += diffs.len() + player.failures.len();
    }
    eprintln!("{report}");
    assert_eq!(problems, 0, "{report}");
}

/// A seeded person writes a note of supported blocks: typos, late fixes,
/// skipped words, undo/redo. The result must equal the note, every seed.
#[test]
fn fuzz_writing_a_note() {
    let src = include_str!("playbooks/notes/expedition.org");
    let original = folio_org::parse(src);
    let seeds: u64 = std::env::var("FOLIO_FUZZ_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4);
    let mut report = String::new();
    for seed in 1..=seeds {
        let script = folio_play::generate::write_human(&original, seed, Default::default());
        let mut cx = app();
        let (view, cx) = open(&mut cx, "");
        let player = play(&view, cx, script.steps);
        let got = view.read_with(cx, |v, _| v.editor.doc.clone());
        let diffs = folio_play::compare::diff(&original, &got);
        if !diffs.is_empty() || !player.failures.is_empty() {
            report.push_str(&format!(
                "\n== seed {seed}: {} differ, {} player failures\n",
                diffs.len(),
                player.failures.len()
            ));
            for d in diffs.iter().take(6) {
                report.push_str(&format!(
                    "  [{}] expected {:?}\n        got      {:?}\n",
                    d.kind.as_deref().unwrap_or("extra"),
                    d.expected,
                    d.got
                ));
            }
            for f in player.failures.iter().take(4) {
                report.push_str(&format!("  player: {}\n", f.lines().next().unwrap_or("")));
            }
        }
    }
    assert!(
        report.is_empty(),
        "replay a seed with: folio --fuzz SOURCE NOTE --seed N{report}"
    );
}
