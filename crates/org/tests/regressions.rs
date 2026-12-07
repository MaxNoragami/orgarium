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

/// `org-element-export-snippet-parser`: `@@backend:value@@` holds no objects, and its value runs to the next `@@`, across lines.
#[test]
fn an_export_snippet_holds_no_objects() {
    let spans = |s: &str| -> Vec<String> {
        org_syntax::spans::spans(s)
            .iter()
            .filter(|sp| !matches!(sp.kind, org_syntax::spans::SpanKind::Opaque(_)))
            .map(|sp| s[sp.range.clone()].to_owned())
            .collect()
    };
    assert!(spans("@@l:\\x@@").is_empty());
    assert!(spans("a @@html:x \\alpha{} <2026-11-30 Mon>\n  @@ b").is_empty());
    assert_eq!(spans("@@html:x \\alpha"), ["\\alpha"], "never closed");
    assert_eq!(spans("@@:x@@ \\alpha"), ["\\alpha"], "no backend");
    assert_eq!(spans("@@a b:x@@ $y$"), ["$y$"], "a space in the backend");
    let doc = org_syntax::parse("[fn:x] @@html:x \\alpha{}\n  @@ *b*\n");
    let BlockKind::Footnote(f) = &doc.blocks[0].kind else {
        panic!("{:?}", doc.blocks[0].kind)
    };
    assert!(f.text.atoms.is_empty(), "{f:?}");
    assert_eq!(f.text.marks.len(), 1, "{f:?}");
}

/// `org-element--latex-end-environment`: `\end{NAME}` in any case, anywhere on a line, then only spaces and tabs; and the name is ASCII letters, digits and `*`.
#[test]
fn a_latex_environment_ends_where_org_ends_it() {
    let env = |src: &str| {
        matches!(
            &org_syntax::parse(src).blocks[0].kind,
            BlockKind::Literal(l) if l.kind == org_model::LiteralKind::LatexEnv
        )
    };
    for src in [
        "\\begin{equation}\n\\end{equation}\n",
        "\\begin{equation}\nx \\END{Equation} \t\n",
        "\\begin{a*}\\end{a*}\n",
    ] {
        assert!(env(src), "{src:?}");
    }
    for src in [
        "\\begin{equation}\n\\end{equation}2\n",
        "\\begin{a b}\n\\end{a b}\n",
        "\\begin{}\n\\end{}\n",
    ] {
        assert!(!env(src), "{src:?}");
    }
}

/// Emacs reads a file with DOS line ends as LF.
#[test]
fn a_latex_environment_reads_the_same_with_crlf_line_ends() {
    let kinds = |src: &str| -> Vec<String> {
        let blocks = org_syntax::parse(src).blocks;
        blocks
            .iter()
            .map(|b| format!("{:?}", b.kind).replace("\\r", ""))
            .collect()
    };
    for lf in [
        "\\begin{equation}\nx\n\\end{equation}\n",
        "a\n\\begin{equation}\nx\n\\end{equation} \nb\n",
        "\\begin{a}\\end{a}\n",
    ] {
        let crlf = lf.replace('\n', "\r\n");
        assert_eq!(kinds(&crlf), kinds(lf), "{crlf:?}");
    }
}

/// Macros, inline Babel calls and inline source blocks hold no objects, as `org-element-macro-parser`, `org-element-inline-babel-call-parser` and `org-element-inline-src-block-parser` read them; a table cell reads no calls or source blocks of its own.
#[test]
fn macros_calls_and_inline_source_hold_no_objects() {
    let objects = |s: &str| -> Vec<String> {
        org_syntax::spans::spans(s)
            .iter()
            .filter(|sp| !matches!(sp.kind, org_syntax::spans::SpanKind::Opaque(_)))
            .map(|sp| s[sp.range.clone()].to_owned())
            .collect()
    };
    for s in [
        "call_f()[[l]]",
        "call_f[\\alpha](\\alpha)[\\alpha]",
        "call_f((\\alpha))",
        "src_x{\\alpha}",
        "src_x[:a \\alpha]{b {\\alpha}}",
        "{{{m(\\alpha)}}}",
        "{{{m(a,\n\\alpha)}}}",
    ] {
        assert!(objects(s).is_empty(), "{s:?}");
    }
    for (s, left) in [
        ("call_f[x] \\alpha", "\\alpha"),
        ("xcall_f(\\alpha)", "\\alpha"),
        ("src_x \\alpha", "\\alpha"),
        ("{{{1m(\\alpha)}}}", "\\alpha"),
        ("{{{m (\\alpha)}}}", "\\alpha"),
    ] {
        assert_eq!(objects(s), [left], "{s:?}");
    }
    let cell = "src_x{\\alpha}";
    assert_eq!(org_syntax::spans::cell_spans(cell).len(), 1);
}

/// An inline footnote runs to the `]` that pairs with its `[`, across lines, as `org-element-footnote-reference-parser` reads it.
#[test]
fn an_inline_footnote_can_span_lines() {
    for s in ["[fn::\n]", "[fn:x:a\nb]", "a [fn::b [c]\nd] e"] {
        let spans = org_syntax::spans::spans(s);
        assert_eq!(spans.len(), 1, "{s:?}");
        assert!(s[spans[0].range.clone()].ends_with(']'), "{s:?}");
    }
}

/// Angle links match `org-link-angle-re` and keep their brackets in table alignment width.
#[test]
fn angle_links_parse_and_align_as_org_reads_them() {
    for s in [
        "<https://x>",
        "<http:>",
        "<HTTP://x>",
        "<file:a b>",
        "<http:a\n  b>",
        "<http:\n  b>",
    ] {
        let spans = org_syntax::spans::spans(s);
        assert_eq!(spans.len(), 1, "{s:?}");
        assert_eq!(&s[spans[0].range.clone()], s, "{s:?}");
        assert!(matches!(
            spans[0].kind,
            org_syntax::spans::SpanKind::Mark {
                kind: org_model::MarkKind::Url,
                ..
            }
        ));
    }
    for s in ["<http:a\n>", "<http:a\n  >", "<http:a\n\nb>", "<unknown:x>"] {
        assert!(org_syntax::spans::spans(s).is_empty(), "{s:?}");
    }
    let doc = org_syntax::parse("| <https://x> |\n| a |\n");
    let BlockKind::Table(t) = &doc.blocks[0].kind else {
        panic!("a table")
    };
    assert_eq!(
        org_syntax::align_table(t),
        "| <https://x> |\n| a           |\n"
    );
}

/// Emphasis inside a link label resets object restrictions, so plain and angle links parse inside it.
#[test]
fn links_inside_emphasis_in_a_link_label_are_read() {
    for (src, inner_link) in [
        ("[[k][*https://x.org*]]", "https://x.org"),
        ("[[k][/https://x.org/]]", "https://x.org"),
        ("[[k][*<https://x.org>*]]", "<https://x.org>"),
    ] {
        let spans = org_syntax::spans::spans(src);
        let org_syntax::spans::SpanKind::Mark { children, .. } = &spans[0].kind else {
            panic!("link in {src:?}")
        };
        let org_syntax::spans::SpanKind::Mark { children, .. } = &children[0].kind else {
            panic!("emphasis in {src:?}")
        };
        assert_eq!(children.len(), 1, "{src:?}");
        assert_eq!(&src[children[0].range.clone()], inner_link, "{src:?}");
    }
    for src in ["[[k][https://x.org]]", "[[k][<https://x.org>]]"] {
        let spans = org_syntax::spans::spans(src);
        let org_syntax::spans::SpanKind::Mark { children, .. } = &spans[0].kind else {
            panic!("link in {src:?}")
        };
        assert!(children.is_empty(), "{src:?}");
    }
}

/// A stray `#+end_` line with no open block stays part of the surrounding paragraph, list item or footnote.
#[test]
fn a_stray_end_line_stays_in_its_paragraph() {
    for src in [
        "a\n#+end_quote\nb\n",
        "a\n#+END_SRC\nb\n",
        "a\n#+end_foo bar\nb\n",
        "a\n#+end\nb\n",
    ] {
        let doc = org_syntax::parse(src);
        assert_eq!(doc.blocks.len(), 1, "{src:?}");
        assert!(matches!(doc.blocks[0].kind, BlockKind::Paragraph(_)));
        assert_eq!(org_syntax::write(&doc), src);
    }
    let item = org_syntax::parse("- item\n  #+end_quote\n  more\n");
    assert_eq!(item.blocks.len(), 1);
    assert!(matches!(item.blocks[0].kind, BlockKind::ListItem(_)));
    let footnote = org_syntax::parse("[fn:1] note\n#+end_quote\nmore\n");
    assert_eq!(footnote.blocks.len(), 1);
    assert!(matches!(footnote.blocks[0].kind, BlockKind::Footnote(_)));
    let end_kw = org_syntax::parse("a\n#+end:\nb\n");
    assert_eq!(end_kw.blocks.len(), 3);
    assert!(matches!(end_kw.blocks[1].kind, BlockKind::Keyword(_)));
}
