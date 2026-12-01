//! What the tests share: input sources, seeded randomness, shrinking, skip reports, and Emacs.
//!
//! [About the tests](../../../docs/testing.org) explains how checks and sources fit together.
pub mod emacs;
pub mod random;
mod rng;
mod run;
mod skip;
mod sources;

pub use rng::{Rng, cases};
pub use run::{Check, Each, run, shrink};
pub use skip::skipped;
pub use sources::{
    Input, corpus_roots, docs, docs_seeds, fixed, notes, random_documents, random_documents_from,
    root, seeds, sources,
};
