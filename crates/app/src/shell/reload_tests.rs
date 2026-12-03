//! Tests for diff-anchored caret remapping across external disk reloads.
use super::reload::remap_caret;

#[test]
fn lines_inserted_above_caret_keep_caret_on_original_text() {
    let old = "first\nsecond target\nthird\n";
    let caret = old.find("target").unwrap();
    let new = "inserted 1\ninserted 2\nfirst\nsecond target\nthird edited\n";
    let mapped = remap_caret(old, caret, new);
    assert_eq!(&new[mapped..mapped + "target".len()], "target");
}

#[test]
fn lines_deleted_above_caret_keep_caret_on_original_text() {
    let old = "drop 1\ndrop 2\nkeep anchor here\ntail old\n";
    let caret = old.find("anchor").unwrap();
    let new = "keep anchor here\ntail new\n";
    let mapped = remap_caret(old, caret, new);
    assert_eq!(&new[mapped..mapped + "anchor".len()], "anchor");
}

#[test]
fn multibyte_insert_before_caret_on_same_line_stays_anchored() {
    let old = "top\nhello world\nbottom\n";
    let caret = old.find("world").unwrap();
    let new = "header\ntop\nhello λβγ world\nbottom changed\n";
    let mapped = remap_caret(old, caret, new);
    assert_eq!(&new[mapped..mapped + "world".len()], "world");
}

#[test]
fn edits_below_caret_leave_caret_unchanged() {
    let old = "first line\nsecond line\n";
    let caret = old.find("line").unwrap();
    let new = "first line\ncompletely rewritten\nextra line\n";
    assert_eq!(remap_caret(old, caret, new), caret);
}

#[test]
fn deleting_caret_line_lands_on_valid_boundary_at_neighbor() {
    let old = "alpha\ngone line\nomega\n";
    let caret = old.find("line").unwrap();
    let new = "alpha\nomega\n";
    let mapped = remap_caret(old, caret, new);
    assert!(new.is_char_boundary(mapped));
    assert_eq!(mapped, new.find("omega").unwrap());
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
