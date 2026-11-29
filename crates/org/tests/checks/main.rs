//! Every parser check over every input source: fixed examples, the docs, random documents, and real notes.
mod element;
mod emacs;
mod exceptions;
mod oracle;
mod parse;

use emacs::{AlignedAsEmacs, SameAsEmacs};
use org_model::BlockKind;
use testkit::emacs::Emacs;
use testkit::{Check, Each, Input, Rng, cases, random, run, skipped};

/// Random documents in `make check`, for the checks that need no Emacs.
const RANDOM: usize = 6000;
/// Random documents in `make check` for each Emacs check.
const RANDOM_EMACS: usize = 600;

/// Reading never panics, writing gives back the bytes, and the canonical form reads the same.
fn parser_checks(what: &str, inputs: impl IntoIterator<Item = Input>) {
    run(
        &format!("{what}: parser checks"),
        inputs,
        &mut Each(parse::check_document),
    );
}

/// The same elements and objects as `org-element`, and tables as `org-table-align` aligns them; SKIPPED without Emacs.
fn emacs_checks(what: &str, inputs: &[Input], private: bool) {
    emacs_check(
        &format!("{what}: same as org-element"),
        inputs.to_vec(),
        |emacs| SameAsEmacs(emacs.private(private)),
    );
    emacs_check(
        &format!("{what}: tables as org-table-align"),
        inputs.to_vec(),
        |emacs| AlignedAsEmacs(emacs.private(private)),
    );
}

fn emacs_check<C: Check>(
    what: &str,
    inputs: impl IntoIterator<Item = Input>,
    check: impl FnOnce(Emacs) -> C,
) {
    match Emacs::find() {
        Ok(emacs) => run(what, inputs, &mut check(emacs)),
        Err(why) => skipped(what, &why),
    }
}

fn fixed_and_docs() -> Vec<Input> {
    testkit::fixed()
        .into_iter()
        .chain(testkit::docs())
        .collect()
}

#[test]
fn fixed_examples_and_docs_pass_the_parser_checks() {
    parser_checks("fixed examples and docs", fixed_and_docs());
}

#[test]
fn random_documents_pass_the_parser_checks() {
    parser_checks(
        "random documents",
        testkit::random_documents(1, cases(RANDOM)),
    );
}

#[test]
fn fixed_examples_and_docs_read_as_emacs_reads_them() {
    emacs_checks("fixed examples and docs", &fixed_and_docs(), false);
}

#[test]
fn random_documents_read_as_emacs_reads_them() {
    emacs_check(
        "random documents: same as org-element",
        testkit::random_documents(7, cases(RANDOM_EMACS)),
        SameAsEmacs,
    );
}

#[test]
fn random_tables_align_as_emacs_aligns_them() {
    emacs_check(
        "random documents: tables as org-table-align",
        testkit::random_documents(7, cases(RANDOM_EMACS)),
        AlignedAsEmacs,
    );
}

#[test]
#[ignore = "real notes; make corpus"]
fn corpus_notes_pass_the_parser_checks() {
    parser_checks("real notes", testkit::notes());
}

#[test]
#[ignore = "real notes; make corpus"]
fn corpus_notes_read_as_emacs_reads_them() {
    emacs_checks("real notes", &testkit::notes(), true);
}

/// Random lines and inline strings, and short documents when `documents`.
fn inline_inputs(seed: u64, documents: bool) -> impl Iterator<Item = Input> {
    let mut rng = Rng::new(seed);
    (0..cases(3000)).map(move |case| {
        let text = match rng.below(2 + usize::from(documents)) {
            0 => random::line(&mut rng),
            1 => random::inline(&mut rng),
            _ => random::document(&mut rng, 3),
        };
        Input::public(format!("inline case {case} of seed {seed}"), text)
    })
}

#[test]
fn random_inline_text_scans() {
    run(
        "inline text",
        inline_inputs(3, true),
        &mut Each(parse::inline_holds),
    );
}

#[test]
fn random_inline_text_with_edited_atoms_rewrites() {
    run(
        "inline text with edited atoms",
        inline_inputs(5, false),
        &mut Each(parse::inline_rewrites),
    );
}

#[test]
fn only_the_heading_a_keyword_captures_may_change() {
    for s in [
        "#+TODO: <2026-11-30\n* <2026-11-30> x\n",
        "#+TODO: [#A]\n* [#A]x :t:\n",
    ] {
        assert_eq!(
            parse::canonical_reads_the_same(org_syntax::parse(s)),
            Ok(()),
            "{s:?}"
        );
    }
    let doc = parse::canonical(&org_syntax::parse(
        "#+TODO: <2026-11-30\n* <2026-11-30> x\n",
    ));
    let mut again = parse::canonical(&org_syntax::parse(&org_syntax::write(&doc)));
    if let BlockKind::Heading(h) = &mut again.blocks[1].kind {
        h.tags = vec!["extra".into()];
    }
    assert!(
        parse::difference(&doc, &again).is_err(),
        "a change beyond the keyword is caught"
    );
}
