//! The cell catalogue.
//!
//! A *cell* is one fully specified recipe: (source document × content
//! reconstruction × container / defect choices) → one synthetic PDF artifact
//! class. This module only ever lists cells the tool can actually build right
//! now; unimplemented axes live in the README roadmap, never as code variants
//! (an advertised option without an implementation is the exact failure mode
//! retired from oxidize-pdf in #903/#931).
//!
//! The original `jpeg-image-page` cell (an image-only page with a byte-
//! passthrough image XObject) was **retired**: oxidize-pdf is an extraction
//! library, not an OCR engine, so an image-only PDF yields no text and exercises
//! no extraction path. The first real cell, `text-page`, does the opposite — it
//! lays a document's *known* text into an extractable content layer so the
//! parser has something to recover.
use crate::pagespec::PageSpec;
use oxidize_pdf::{text::Font, Document, Page};

#[derive(Debug, Clone, Copy)]
pub struct Cell {
    pub id: &'static str,
    pub version: &'static str,
    /// Source material this cell accepts (a normalized shape, not a corpus
    /// codec).
    pub accepts: &'static [&'static str],
    /// Why this cell exists, tied to a named extraction/recovery capability of
    /// oxidize-pdf (the rule: no axis without evidence).
    pub justification: &'static str,
}

/// Implemented cells. Each addition must carry a justification naming the
/// extraction or recovery branch it stresses and the real document need behind
/// it.
pub const CELLS: &[Cell] = &[Cell {
    id: "text-page",
    version: "0",
    accepts: &["pagespec-json"],
    justification: "baseline content-reconstruction cell: a document's known text \
        blocks placed as a real PDF text layer, so oxidize-pdf (no OCR) has an \
        extractable content layer to recover; the reference point for the \
        encoding/typography/layout/tagging/defect axes (evidence: #948 receipts \
        that only exist as images, e.g. SROIE).",
}];

pub fn lookup(id: &str) -> Option<&'static Cell> {
    CELLS.iter().find(|c| c.id == id)
}

/// The fixed logical PDF date pinned into every generated document so byte
/// output is reproducible across runs; the wall clock of the run is recorded
/// separately in the manifest.
pub const PINNED_PDF_DATE: &str = "2026-01-01T00:00:00+00:00";

/// Build the cell artifact from the source document.
pub fn generate(cell: &Cell, source: &[u8]) -> Result<Vec<u8>, String> {
    match cell.id {
        "text-page" => build_text_page(source),
        other => Err(format!("cell {other} is not implemented")),
    }
}

/// text-page v0: place each known text block at its bbox with a standard font,
/// producing a content layer whose exact strings are recoverable. The ground
/// truth is the block text (from the source annotation), which exists before the
/// PDF does.
fn build_text_page(source: &[u8]) -> Result<Vec<u8>, String> {
    let spec = PageSpec::from_json(source)?;

    let mut doc = Document::new();
    // The writer stamps BOTH metadata dates; pinning them is what makes byte
    // output reproducible across runs.
    let date = chrono::DateTime::parse_from_rfc3339(PINNED_PDF_DATE)
        .map_err(|e| e.to_string())?
        .with_timezone(&chrono::Utc);
    doc.set_creation_date(date);
    doc.set_modification_date(date);

    let mut page = Page::new(spec.width, spec.height);
    {
        let gc = page.graphics();
        for block in &spec.blocks {
            // The simple (WinAnsi) path writes `(text) Tj` verbatim for
            // Latin-1 text, so the block strings stay recoverable byte-for-byte.
            gc.set_font(Font::Helvetica, PageSpec::font_size(&block.bbox));
            gc.draw_text(&block.text, block.bbox[0], spec.baseline_y(&block.bbox))
                .map_err(|e| format!("draw_text: {e}"))?;
        }
    }
    doc.add_page(page);

    // Baseline emits the content stream uncompressed: the ground-truth strings
    // are then directly recoverable/verifiable, and the container is
    // spec-controlled. Stream compression becomes its own container-axis variant.
    let config = oxidize_pdf::writer::WriterConfig {
        compress_streams: false,
        ..Default::default()
    };
    doc.to_bytes_with_config(config)
        .map_err(|e| format!("save: {e}"))
}
