//! oxidize-pdf-corpusgen: generator of synthetic, text-extractable PDFs.
//!
//! Library surface: the normalized page specification (`pagespec`), the cell
//! catalogue (`cells`) and the sealed run manifest (`manifest`). The binary
//! wraps them into a CLI. Read the README before generating anything: the code
//! is MIT; generated outputs are DERIVED DATA of the source documents/corpora
//! and inherit their terms — never publish outputs as if they were ours.
pub mod cells;
pub mod defect;
pub mod html_table;
pub mod layout;
pub mod manifest;
pub mod pagespec;
