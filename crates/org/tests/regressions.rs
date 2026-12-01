//! Inputs the fuzzer found, read as Org reads them.
use org_model::{BlockKind, DrawerBody, Heading};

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

/// The drawer right under `* H`, and its properties' keys and values if Org reads it as a property drawer.
fn drawer_under_heading(body: &str) -> Option<Vec<(String, String)>> {
    let doc = org_syntax::parse(&format!("* H\n{body}"));
    match &doc.blocks.get(1).map(|b| &b.kind) {
        Some(BlockKind::Drawer(d)) => match &d.body {
            org_model::DrawerBody::Properties(p) => {
                Some(p.iter().map(|p| (p.key.clone(), p.value.clone())).collect())
            }
            org_model::DrawerBody::Lines(_) => None,
        },
        other => panic!("{body:?} read as {other:?}"),
    }
}

/// `org-property-drawer-re`: each line is `:KEY:` with no whitespace in the key, at any indentation, then the end of the line or a space and a value.
#[test]
fn property_lines_are_read_as_org_property_drawer_re_reads_them() {
    let pairs = |p: &[(&str, &str)]| -> Option<Vec<(String, String)>> {
        Some(
            p.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
    };
    let indented = ":PROPERTIES:\n  :ID: x\n\t:CREATED: today\n:END:\n";
    assert_eq!(
        drawer_under_heading(indented),
        pairs(&[("ID", "x"), ("CREATED", "today")])
    );
    let spaced = ":PROPERTIES:\n:ID with space: x\n:END:\n";
    assert_eq!(drawer_under_heading(spaced), None, "a key with a space");
    let colons = ":PROPERTIES:\n:a:b: v\n:empty:\n:END:\n";
    assert_eq!(
        drawer_under_heading(colons),
        pairs(&[("a:b", "v"), ("empty", "")])
    );
    assert_eq!(
        drawer_under_heading(":PROPERTIES:\n:x:y\n:END:\n"),
        None,
        "no space after the key"
    );
}

#[test]
fn the_files_properties_follow_one_comment_at_most() {
    let properties = |src: &str| {
        let doc = org_syntax::parse(src);
        let drawer = doc.blocks.last().map(|b| &b.kind);
        matches!(drawer, Some(BlockKind::Drawer(d)) if matches!(d.body, DrawerBody::Properties(_)))
    };
    let drawer = ":PROPERTIES:\n:Y: \n:END:\n";
    assert!(properties(drawer));
    assert!(
        properties(&format!("# a\n# b\n{drawer}")),
        "one comment of two lines"
    );
    assert!(!properties(&format!("#\n\n#\n{drawer}")), "two comments");
    assert!(
        !properties(&format!("Text.\n{drawer}")),
        "after a paragraph"
    );
}
