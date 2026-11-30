//! Inputs the fuzzer found, read as Org reads them.
use org_model::{BlockKind, Heading};

fn heading(src: &str) -> Heading {
    match org_syntax::parse(src)
        .blocks
        .into_iter()
        .next()
        .map(|b| b.kind)
    {
        Some(BlockKind::Heading(h)) => h,
        other => panic!("{src:?} read as {other:?}"),
    }
}

#[test]
fn tags_after_an_empty_title_stay_tags() {
    for (src, tags) in [
        ("*  :g:\n", ["g"]),
        ("* \t:a:", ["a"]),
        ("* :tagsonly:\n", ["tagsonly"]),
        ("* TODO  :b:", ["b"]),
    ] {
        assert_eq!(heading(src).tags, tags, "{src:?}");
    }
}

#[test]
fn todo_word_without_a_complete_suffix_is_a_keyword() {
    let k = org_syntax::TodoKeywords::of(&org_syntax::parse("#+TODO: ( DONE\n"));
    assert_eq!(
        (k.open, k.done),
        (vec!["(".to_owned()], vec!["DONE".to_owned()])
    );
}

#[test]
fn dates_need_four_digit_years() {
    for s in ["[-124-11-25]", "<+124-11-25 Mon>", "[0124-1a-25]"] {
        assert!(org_syntax::parse_timestamp(s).is_none(), "{s}");
    }
    assert!(org_syntax::parse_timestamp("[0124-11-25]").is_some());
}

#[test]
fn rich_text_drops_the_zero_width_spaces_that_emacs_keeps() {
    let s = "a\u{200b}*bc*\u{200b}de";
    assert_eq!(org_syntax::parse_inline(s).text, "abcde");
    let spans = org_syntax::spans::spans(s);
    assert_eq!(&s[spans[0].range.clone()], "*bc*");
}

#[test]
fn a_star_and_a_tab_at_the_margin_ends_a_paragraph() {
    for src in ["a ~x\nb\n*\t- c ~y~ d\n", "a ~x\n*\nc ~y~\n"] {
        let doc = org_syntax::parse(src);
        let kinds: Vec<_> = doc
            .blocks
            .iter()
            .map(|b| matches!(b.kind, BlockKind::Paragraph(_)))
            .collect();
        assert_eq!(kinds, [true, true], "two paragraphs in {src:?}");
        assert_eq!(org_syntax::write(&doc), src);
    }
}
