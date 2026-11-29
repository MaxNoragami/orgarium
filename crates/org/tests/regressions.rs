//! Inputs the fuzzer found: each reads the same once written from its structure, as after an edit.
use org_model::{Document, Mark, MarkKind, Rich};

/// `src` written from its structure, and that text read again.
fn rewritten(src: &str) -> (String, Document, Document) {
    let mut doc = org_syntax::parse(src);
    assert_eq!(org_syntax::write(&doc), src);
    doc.forget_sources();
    let written = org_syntax::write(&doc);
    let mut again = org_syntax::parse(&written);
    again.forget_sources();
    (written, doc, again)
}

fn reads_the_same(src: &str) -> String {
    let (written, doc, again) = rewritten(src);
    assert_eq!(doc, again, "{src:?} written as {written:?}");
    written
}

#[test]
fn heading_with_only_a_keyword_or_priority_keeps_it() {
    assert_eq!(reads_the_same("* TODO  "), "* TODO ");
    assert_eq!(reads_the_same("* TODO \t\n"), "* TODO \n");
    assert_eq!(reads_the_same("* TODO [#B]  "), "* TODO [#B]");
    assert_eq!(reads_the_same("* [#A] \r\n"), "* [#A]\r\n");
    assert_eq!(reads_the_same("* TODO  [#A] x"), "* TODO [#A] x");
    assert_eq!(reads_the_same("* TODO Task  "), "* TODO Task  ");
}

#[test]
fn tags_after_an_empty_title_stay_tags() {
    assert_eq!(reads_the_same("*  :g:\n"), "* :g:\n");
    assert_eq!(reads_the_same("* \t:a:"), "* :a:");
    assert_eq!(reads_the_same("* :tagsonly:\n"), "* :tagsonly:\n");
    assert_eq!(reads_the_same("* TODO  :b:"), "* TODO :b:");
}

#[test]
fn todo_word_without_a_complete_suffix_is_a_keyword() {
    reads_the_same("*   \n#+TODO: (\n");
    reads_the_same("#+TODO: (x) A\n* x\n");
    let k = org_syntax::TodoKeywords::of(&org_syntax::parse("#+TODO: ( DONE\n"));
    assert_eq!(
        (k.open, k.done),
        (vec!["(".to_owned()], vec!["DONE".to_owned()])
    );
}

#[test]
fn edited_entity_keeps_braces_before_a_letter() {
    assert_eq!(reads_the_same("\\alpha{}l"), "\\alpha{}l");
    assert_eq!(reads_the_same("\\alpha{}{}"), "\\alpha{}{}");
    assert_eq!(reads_the_same("\\alpha{} b"), "\\alpha{} b");
    assert_eq!(reads_the_same("\\alpha[[h][t]]"), "\\alpha[[h][t]]");
    assert_eq!(reads_the_same("\\alpha{"), "\\alpha{");
}

#[test]
fn zero_width_spaces_next_to_emphasis_survive() {
    reads_the_same("\u{200b}\u{200b}*d*");
    reads_the_same("*é\n**\u{200b} ");
    reads_the_same("*b*\u{200b}\u{200b}x");
    assert_eq!(
        reads_the_same("a\u{200b}*bc*\u{200b}de"),
        "a\u{200b}*bc*\u{200b}de"
    );
}

#[test]
fn dates_need_four_digit_years() {
    for s in ["[-124-11-25]", "<+124-11-25 Mon>", "[0124-1a-25]"] {
        assert!(org_syntax::parse_timestamp(s).is_none(), "{s}");
        assert_eq!(reads_the_same(s), s);
    }
    assert!(org_syntax::parse_timestamp("[0124-11-25]").is_some());
}

#[test]
fn one_zero_width_space_separates_two_emphases() {
    assert_eq!(reads_the_same("*a*\u{200b}*b*"), "*a*\u{200b}*b*");
    reads_the_same("\u{200b}*** ");
    reads_the_same(" \u{200b}*b*");
}

#[test]
fn edited_entity_in_a_command_argument_keeps_braces() {
    for s in [
        "\\n{\\alpha{}}",
        "\\b{\\alpha{} }",
        "\\alpha[[h][t]]",
        "x \\alpha{}{}",
    ] {
        let bare = |s: &str| {
            let mut r = org_syntax::parse_inline(s);
            r.atoms.iter_mut().for_each(|a| a.source = None);
            r
        };
        let written = org_syntax::write_inline(&bare(s));
        assert_eq!(bare(&written), bare(s), "{s:?} written as {written:?}");
    }
}

#[test]
fn rich_text_drops_the_zero_width_spaces_that_emacs_keeps() {
    let s = "a\u{200b}*bc*\u{200b}de";
    assert_eq!(org_syntax::parse_inline(s).text, "abcde");
    let spans = org_syntax::spans::spans(s);
    assert_eq!(&s[spans[0].range.clone()], "*bc*");
}

#[test]
fn emphasis_around_a_link_of_whitespace_stays() {
    assert_eq!(reads_the_same("+[[k][\n]]+ "), "+[[k][\n]]+ ");
    assert_eq!(reads_the_same("*[[k][ x ]]* y"), "*[[k][ x ]]* y");
}

#[test]
fn bold_inside_or_around_a_link_is_written_as_nested() {
    let rich = |marks: [MarkKind; 2]| Rich {
        text: " x ".into(),
        marks: marks.map(|kind| Mark { range: 0..3, kind }).to_vec(),
        atoms: vec![],
    };
    let link = || MarkKind::Link("k".into());
    let inside = org_syntax::write_inline(&rich([link(), MarkKind::Bold]));
    assert_eq!(
        inside, "[[k][ *x* ]]",
        "the oracle checks Emacs reads bold inside the link"
    );
    let around = org_syntax::write_inline(&rich([MarkKind::Bold, link()]));
    assert_eq!(
        around, "*[[k][ x ]]*",
        "the oracle checks Emacs reads the link inside bold"
    );
}

#[test]
fn an_entity_without_a_spelling_is_written_with_braces() {
    let mut r = org_syntax::parse_inline("\\alpha x and \\beta{}y and \\_  z");
    r.atoms.iter_mut().for_each(|a| a.source = None);
    assert_eq!(
        org_syntax::write_inline(&r),
        "\\alpha{} x and \\beta{}y and \\_  z"
    );
}
