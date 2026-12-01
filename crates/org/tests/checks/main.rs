//! Every parser check over every input source: fixed examples, the frozen sources, random documents, and real notes; and, for `make docs-fuzz`, the live docs.
mod element;
mod emacs;
mod exceptions;
mod oracle;
mod parse;

use emacs::{AlignedAsEmacs, SameAsEmacs};
use testkit::emacs::Emacs;
use testkit::{Check, Each, Input, Rng, cases, random, run, skipped};

/// Random documents in `make check`, for the checks that need no Emacs.
const RANDOM: usize = 6000;
/// Random documents in `make check` for each Emacs check.
const RANDOM_EMACS: usize = 600;

/// Reading never panics and writing gives back the bytes.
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

fn fixed_and_sources() -> Vec<Input> {
    testkit::fixed()
        .into_iter()
        .chain(testkit::sources())
        .collect()
}

#[test]
fn fixed_examples_and_sources_pass_the_parser_checks() {
    parser_checks("fixed examples and sources", fixed_and_sources());
}

#[test]
fn random_documents_pass_the_parser_checks() {
    parser_checks(
        "random documents",
        testkit::random_documents(1, cases(RANDOM)),
    );
}

#[test]
fn fixed_examples_and_sources_read_as_emacs_reads_them() {
    emacs_checks("fixed examples and sources", &fixed_and_sources(), false);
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

/// Random documents cut from the docs as they are now.
fn docs_documents(seed: u64, n: usize) -> impl Iterator<Item = Input> {
    testkit::random_documents_from(testkit::docs_seeds(), seed, n).map(|mut input| {
        input.name = format!("docs {}", input.name);
        input
    })
}

#[test]
#[ignore = "the live docs; make docs-fuzz"]
fn docs_pass_the_parser_checks() {
    parser_checks("docs", testkit::docs());
    parser_checks(
        "random documents from docs",
        docs_documents(1, cases(RANDOM)),
    );
}

#[test]
#[ignore = "the live docs; make docs-fuzz"]
fn docs_read_as_emacs_reads_them() {
    emacs_checks("docs", &testkit::docs(), false);
    emacs_check(
        "random documents from docs: same as org-element",
        docs_documents(7, cases(RANDOM_EMACS)),
        SameAsEmacs,
    );
    emacs_check(
        "random documents from docs: tables as org-table-align",
        docs_documents(7, cases(RANDOM_EMACS)),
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
