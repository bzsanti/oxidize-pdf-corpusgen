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
//! no extraction path. `text-page` does the opposite — it reconstructs the
//! document's known content as a real, *embedded-font* text layer the parser can
//! recover.
use crate::pagespec::PageSpec;
use oxidize_pdf::{Document, Font, Page};

#[derive(Debug, Clone, Copy)]
pub struct Cell {
    pub id: &'static str,
    pub version: &'static str,
    /// Source material this cell accepts (a normalized shape, not a corpus codec).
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
        laid as a real embedded-font text layer, so oxidize-pdf (no OCR) has \
        extractable content; reference point for encoding/typography/layout/\
        tagging/defect axes (evidence: #948 documents that exist only as images).",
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

/// Whether the pinned embedded font is materialized (used by tests to skip
/// generation when the font has not been downloaded).
pub fn font_is_available() -> bool {
    font_path().is_file()
}

/// Resolve the pinned font to embed: `CORPUSGEN_FONT` if set, else the
/// download.sh-materialized `fonts/files/NotoSansSC.ttf`. Font bytes are never
/// committed (README rule 1); run `bash fonts/download.sh` first.
fn font_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("CORPUSGEN_FONT") {
        return std::path::PathBuf::from(p);
    }
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fonts")
        .join("files")
        .join("NotoSansSC.ttf")
}

/// text-page v0: place each block's content as live text, in reading order, with
/// a pinned real font embedded (`/Type0` + `/ToUnicode`, so it is extractable).
/// Full fidelity (script-specific fonts, tables rebuilt as structure, equations
/// rendered) is the roadmap; this lays the extractable baseline faithfully.
fn build_text_page(source: &[u8]) -> Result<Vec<u8>, String> {
    let spec = PageSpec::from_json(source)?;

    let path = font_path();
    let font = std::fs::read(&path).map_err(|_| {
        format!(
            "embedded font not found at {} — run `bash fonts/download.sh` \
             (or set CORPUSGEN_FONT to a TTF)",
            path.display()
        )
    })?;

    let mut doc = Document::new();
    let date = chrono::DateTime::parse_from_rfc3339(PINNED_PDF_DATE)
        .map_err(|e| e.to_string())?
        .with_timezone(&chrono::Utc);
    doc.set_creation_date(date);
    doc.set_modification_date(date);
    doc.add_font_from_bytes("CellFont", font)
        .map_err(|e| format!("add_font: {e}"))?;

    let mut page = Page::new(spec.width, spec.height);
    for block in &spec.blocks {
        let content = block
            .text
            .as_deref()
            .or(block.latex.as_deref())
            .map(str::to_string)
            .or_else(|| block.html.as_deref().map(strip_html))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let Some(content) = content else { continue };
        page.text()
            .set_font(
                Font::Custom("CellFont".into()),
                PageSpec::font_size(&block.bbox),
            )
            .at(block.bbox[0], spec.baseline_y(&block.bbox))
            .write(&content)
            .map_err(|e| format!("write: {e}"))?;
    }
    doc.add_page(page);

    // Emit the content stream uncompressed so the layout is directly verifiable;
    // stream compression is a later container-axis variant.
    let config = oxidize_pdf::writer::WriterConfig {
        compress_streams: false,
        ..Default::default()
    };
    doc.to_bytes_with_config(config)
        .map_err(|e| format!("save: {e}"))
}

/// Crude tag stripper for interim table rendering (visible cell text only).
fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
