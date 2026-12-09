//! The caret stays on the same text when a note is reloaded after a change on disk.
use super::reload::remap_caret;

#[test]
fn the_caret_stays_on_its_text_across_edits_around_it() {
    // What the note was, the word the caret was on, what it is now, and the word the caret lands on.
    let cases = [
        (
            "first\nsecond target\nthird\n",
            "target",
            "inserted 1\ninserted 2\nfirst\nsecond target\nthird edited\n",
            "target",
        ),
        (
            "drop 1\ndrop 2\nkeep anchor here\ntail old\n",
            "anchor",
            "keep anchor here\ntail new\n",
            "anchor",
        ),
        (
            "top\nhello world\nbottom\n",
            "world",
            "header\ntop\nhello λβγ world\nbottom changed\n",
            "world",
        ),
        (
            "first line\nsecond line\n",
            "line",
            "first line\ncompletely rewritten\nextra line\n",
            "line",
        ),
        // The caret's own line deleted: it lands at the start of the next.
        (
            "alpha\ngone line\nomega\n",
            "line",
            "alpha\nomega\n",
            "omega",
        ),
    ];
    for (old, on, new, lands) in cases {
        let mapped = remap_caret(old, old.find(on).unwrap(), new);
        assert_eq!(mapped, new.find(lands).unwrap(), "{old:?} -> {new:?}");
    }
}

#[test]
fn remap_always_returns_valid_char_boundary_within_bounds() {
    let samples = [
        "",
        "a",
        "λ\nβ\nγ",
        "line 1\nline 2\nline 3\n",
        "😀🎉\nfoo\nbar baz\n",
    ];
    for old in samples {
        for new in samples {
            for pos in 0..=old.len() + 2 {
                let out = remap_caret(old, pos, new);
                assert!(out <= new.len(), "out of bounds: {out} > {}", new.len());
                assert!(new.is_char_boundary(out), "not char boundary: {out}");
            }
        }
    }
}
