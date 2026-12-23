//! oxidize-pdf-corpusgen: deterministic PDF corpus factory.
//!
//! Library surface: the cell catalogue and the sealed run manifest. The
//! binary wraps them into a CLI. Read the README before generating anything:
//! the code is MIT; generated outputs are DERIVED DATA of the source corpora
//! and inherit their terms — never publish outputs as if they were ours.
pub mod cells;
pub mod manifest;
