//! The cell catalogue.
//!
//! A *cell* is one fully specified recipe: (source image codec × container
//! choices × defect injections) → one PDF artifact class. This module only
//! ever lists cells the tool can actually build right now: unimplemented axes
//! live in the README roadmap, never as code variants (an advertised option
//! without an implementation is the exact failure mode retired from
//! oxidize-pdf in #903/#931).
use oxidize_pdf::{Document, Image, Page};

#[derive(Debug, Clone, Copy)]
pub struct Cell {
    pub id: &'static str,
    pub version: &'static str,
    pub accepts: &'static [&'static str],
    /// Why this cell exists, tied to a real-world case (the rule: no axis
    /// without evidence).
    pub justification: &'static str,
}

/// Implemented cells. Grow this list as axes land; each addition must carry a
/// justification naming the real corpus or issue that demands it.
pub const CELLS: &[Cell] = &[Cell {
    id: "jpeg-image-page",
    version: "0",
    accepts: &["jpeg"],
    justification: "baseline container cell: a scanner-style single JPEG wrapped \
        as one image-XObject page with byte-passthrough of the encoded stream; \
        the reference point for every later axis (JPX/JBIG2 per #950, rotation \
        per #910, xref/object-stream containers, defect injection per the T6 \
        generation gap).",
}];

pub fn lookup(id: &str) -> Option<&'static Cell> {
    CELLS.iter().find(|c| c.id == id)
}

/// The fixed logical PDF date pinned into every generated document so byte
/// output is reproducible across runs; the wall clock of the run is recorded
/// separately in the manifest.
pub const PINNED_PDF_DATE: &str = "2026-01-01T00:00:00+00:00";

/// Build the cell artifact from the exact source image bytes. Passthrough is
/// the contract: the generator never re-encodes the source image (that would
/// replace third-party ground truth with our own assertion).
pub fn generate(cell: &Cell, jpeg: &[u8]) -> Result<Vec<u8>, String> {
    if cell.id != "jpeg-image-page" {
        return Err(format!("cell {} is not implemented", cell.id));
    }
    let image = Image::from_jpeg_data(jpeg.to_vec()).map_err(|e| format!("source image: {e}"))?;
    let w = image.width() as f64;
    let h = image.height() as f64;

    let mut doc = Document::new();
    // The writer stamps BOTH metadata dates (XMP CreateDate/ModifyDate);
    // pinning them is what makes byte output reproducible across runs.
    let date = chrono::DateTime::parse_from_rfc3339(PINNED_PDF_DATE)
        .map_err(|e| e.to_string())?
        .with_timezone(&chrono::Utc);
    doc.set_creation_date(date);
    doc.set_modification_date(date);

    let mut page = Page::new(w, h);
    page.add_image("Im0", image);
    page.draw_image("Im0", 0.0, 0.0, w, h)
        .map_err(|e| format!("draw: {e}"))?;
    doc.add_page(page);

    doc.to_bytes().map_err(|e| format!("save: {e}"))
}

/// Passthrough proof used by the smoke test: the DCT-encoded source stream
/// must appear intact inside the generated PDF (the cell wraps, it never
/// re-emits). A cell is only ever shipped with this property asserted,
/// because the point of the tool is that the source is the ground truth.
pub fn embeds_source_verbatim(pdf: &[u8], jpeg: &[u8]) -> bool {
    pdf.windows(jpeg.len()).any(|w| w == jpeg)
}
