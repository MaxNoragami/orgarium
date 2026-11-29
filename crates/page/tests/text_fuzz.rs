//! Random notes laid out and edited in a real window: no panic, and every block laid out with a height.
mod common;
#[allow(dead_code)]
#[path = "../../org/tests/fuzz/random.rs"]
mod random;

use common::{app, open_text};
use random::Rng;

const KEYS: &[&str] = &[
    "down",
    "up",
    "left",
    "right",
    "end",
    "home",
    "enter",
    "backspace",
    "delete",
    "tab",
];

#[test]
fn random_notes_lay_out_and_take_keys() {
    let seeds = random::seeds();
    let mut rng = Rng::new(6);
    for case in 0..random::cases(12) {
        let note = match rng.below(2) {
            0 => random::document(&mut rng, 20),
            _ => seeds[rng.below(seeds.len())].chars().take(3000).collect(),
        };
        let mut cx = app();
        let (view, cx) = open_text(&mut cx, &note);
        for _ in 0..12 {
            match rng.below(3) {
                0 => cx.simulate_input(&random::insertion(&mut rng, &seeds)),
                _ => cx.simulate_keystrokes(rng.pick(KEYS)),
            }
            cx.run_until_parked();
        }
        let (boxes, blocks, text) = view.read_with(cx, |v, _| {
            let note = &v.editor.note;
            (
                v.block_boxes(),
                note.doc().blocks.len(),
                v.text().to_owned(),
            )
        });
        assert_eq!(
            boxes.len(),
            blocks,
            "case {case}: a box per block of {text:?}"
        );
        for (n, (_, height)) in boxes.iter().enumerate() {
            assert!(
                *height > gpui::px(0.),
                "case {case}: block {n} has no height in {text:?}"
            );
        }
    }
}
