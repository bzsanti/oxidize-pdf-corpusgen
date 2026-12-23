//! The cell catalogue.
//!
//! A *cell* is one fully specified recipe: (source document × content
//! reconstruction × container / defect choices) → one synthetic PDF artifact
//! class. This module only ever lists cells the tool can actually build right
//! now; unimplemented axes live in the README roadmap, never as code variants
//! (an advertised option without an implementation is the exact failure mode
//! retired from oxidize-pdf in #903/#931).
//!
//! The previous catalogue entry — `jpeg-image-page`, an image-only page with a
//! byte-passthrough image XObject — has been **retired**. oxidize-pdf is an
//! extraction library, not an OCR engine: it returns no text from an
//! image-only page, so that cell exercised no extraction behaviour. A cell is
//! only worth building once it produces a PDF with a real text/structure layer
//! reconstructed from a document's ground truth (see README, "Cell model").
#[derive(Debug, Clone, Copy)]
pub struct Cell {
    pub id: &'static str,
    pub version: &'static str,
    /// Source material this cell accepts (codec for an embedded image, or an
    /// annotation shape for reconstructed content).
    pub accepts: &'static [&'static str],
    /// Why this cell exists, tied to a named extraction/recovery capability of
    /// oxidize-pdf (the rule: no axis without evidence).
    pub justification: &'static str,
}

/// Implemented cells. **Empty by design**: no text-bearing cell has landed
/// yet. Grow this list as axes land; each addition must carry a justification
/// naming the extraction or recovery branch it stresses.
pub const CELLS: &[Cell] = &[];

pub fn lookup(id: &str) -> Option<&'static Cell> {
    CELLS.iter().find(|c| c.id == id)
}

/// The fixed logical PDF date pinned into every generated document so byte
/// output is reproducible across runs; the wall clock of the run is recorded
/// separately in the manifest.
pub const PINNED_PDF_DATE: &str = "2026-01-01T00:00:00+00:00";

/// Build the cell artifact from the source document.
///
/// No cell is implemented yet, so this always reports that fact instead of
/// silently emitting an image-only PDF that would exercise no extraction path.
/// The first real implementation reconstructs a text/structure layer from the
/// source annotation (OmniDocBench v1.6 / SROIE / CORD shapes); until then the
/// `wrap` command has nothing to build.
pub fn generate(cell: &Cell, _source: &[u8]) -> Result<Vec<u8>, String> {
    Err(format!(
        "cell {} v{} is not implemented: no text-bearing cell exists yet \
         (image-only pages exercise no extraction in oxidize-pdf — see README)",
        cell.id, cell.version
    ))
}
