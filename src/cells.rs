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
use crate::defect::Defect;
use crate::html_table;
use crate::pagespec::{Kind, PageSpec};
use image::GenericImageView;
use oxidize_pdf::text::{Table, TableCell, TableOptions};
use oxidize_pdf::{Document, Font, Image as OtpImage, Page};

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
pub const CELLS: &[Cell] = &[
    Cell {
        id: "text-page",
        version: "0",
        accepts: &["pagespec-json"],
        justification: "baseline content-reconstruction cell: a document's known text \
            laid as a real embedded-font text layer (tables as structure, \
            equations/figures as image crops), so oxidize-pdf (no OCR) has extractable \
            content; reference point for every axis (evidence: #948 documents that exist \
            only as images).",
    },
    Cell {
        id: "text-page-missing-eof",
        version: "0",
        accepts: &["pagespec-json"],
        justification: "defect axis: faithful page with the trailing startxref/%%EOF \
            removed, stressing oxidize-pdf MissingEOF recovery (FixStructure).",
    },
    Cell {
        id: "text-page-truncated",
        version: "0",
        accepts: &["pagespec-json"],
        justification: "defect axis: faithful page cut mid-trailer, stressing \
            TruncatedFile recovery (ExtractContent).",
    },
    Cell {
        id: "text-page-corrupt-xref",
        version: "0",
        accepts: &["pagespec-json"],
        justification: "defect axis: faithful page with an invalid startxref offset, \
            stressing CorruptXRef recovery (RebuildXRef).",
    },
    Cell {
        id: "text-page-invalid-header",
        version: "0",
        accepts: &["pagespec-json"],
        justification: "defect axis: faithful page with a broken %PDF signature, \
            stressing InvalidHeader recovery (FixStructure).",
    },
];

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
        // Defect cells: build the faithful page, then apply one deterministic
        // container mutation. The embedded content streams stay intact.
        id if id.starts_with("text-page-") => {
            let defect = Defect::from_id(id).ok_or_else(|| format!("unknown cell {id}"))?;
            let clean = build_text_page(source)?;
            Ok(defect.apply(&clean))
        }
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

    // The source document image, if resolvable, lets equations/figures be
    // reconstructed as faithful crops of the original (their pixel truth).
    let source_img = load_source_image(&spec);
    let mut fig = 0usize;

    let mut page = Page::new(spec.width, spec.height);
    for block in &spec.blocks {
        // Equations/figures: reconstruct from the original region when possible.
        if matches!(block.kind, Kind::Figure | Kind::Equation) {
            if let Some(im) = &source_img {
                if embed_crop(&mut page, &spec, im, block, fig)? {
                    fig += 1;
                    continue;
                }
            }
        }
        // Tables become real PDF table structure; everything else is a text run.
        if block.kind == Kind::Table {
            if let Some(html) = block.html.as_deref() {
                if render_table(&mut page, &spec, block, html)? {
                    continue;
                }
            }
        }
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

/// Render one OmniDocBench table block as a real PDF table (rows/cells with
/// colspan/rowspan), sized to its original footprint so `Table::render`'s
/// silent-overflow behaviour cannot push rows off the page: the table's top-left
/// sits at the block box and the total height is forced to the box height.
/// Returns `false` when the html yields no usable grid (caller falls back to a
/// text run).
fn render_table(
    page: &mut Page,
    spec: &PageSpec,
    block: &crate::pagespec::Block,
    html: &str,
) -> Result<bool, String> {
    let parsed = html_table::parse(html);
    let n_rows = parsed.rows.len();
    if n_rows == 0 || parsed.num_columns() == 0 {
        return Ok(false);
    }

    let [x0, y0, x1, y1] = block.bbox;
    let (w, h) = (x1 - x0, y1 - y0);
    if w <= 0.0 || h <= 0.0 {
        return Ok(false);
    }

    let mut table = Table::with_equal_columns(parsed.num_columns(), w);
    // Top-left of the box in PDF user space (y is up; the box y0 is measured
    // from the image top).
    table.set_position(x0, spec.height - y0);
    let opts = TableOptions {
        font: Font::Custom("CellFont".into()),
        font_size: (h / n_rows as f64).clamp(4.0, 18.0) * 0.7,
        // Force the whole table into the box height so no row falls off-page.
        row_height: h / n_rows as f64,
        ..Default::default()
    };
    table.set_options(opts);

    for row in &parsed.rows {
        let mut cells = Vec::with_capacity(row.cells.len());
        for c in &row.cells {
            let mut cell = TableCell::with_colspan(c.text.clone(), c.colspan.max(1));
            cell.set_rowspan(c.rowspan.max(1));
            cells.push(cell);
        }
        table
            .add_custom_row(cells)
            .map_err(|e| format!("table row: {e}"))?;
    }
    page.add_table(&table)
        .map_err(|e| format!("add_table: {e}"))?;
    Ok(true)
}

/// Resolve the source document image from `CORPUSGEN_IMAGE_ROOT` + `page_id`
/// (the corpus image path recorded by the extractor). `None` if not configured
/// or unreadable — equations/figures then fall back to their text/latex form.
fn load_source_image(spec: &PageSpec) -> Option<image::DynamicImage> {
    let root = std::env::var("CORPUSGEN_IMAGE_ROOT").ok()?;
    let path = std::path::Path::new(&root).join(&spec.page_id);
    image::ImageReader::open(&path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()
}

/// Crop a block's region from the source image and embed it as an image XObject
/// at the same rect, faithfully reproducing the original (equation/figure).
/// Coords are top-left image px → PDF bottom-left user space (1 px = 1 pt).
fn embed_crop(
    page: &mut Page,
    spec: &PageSpec,
    img: &image::DynamicImage,
    block: &crate::pagespec::Block,
    idx: usize,
) -> Result<bool, String> {
    let [x0, y0, x1, y1] = block.bbox;
    let (iw, ih) = img.dimensions();
    // Clamp to image bounds; a degenerate/empty region cannot be embedded.
    let x = x0.clamp(0.0, iw as f64).round() as u32;
    let y = y0.clamp(0.0, ih as f64).round() as u32;
    let w = (x1 - x0).max(0.0).round() as u32;
    let h = (y1 - y0).max(0.0).round() as u32;
    if w == 0 || h == 0 || x >= iw || y >= ih {
        return Ok(false);
    }
    let w = w.min(iw - x);
    let h = h.min(ih - y);

    let crop = img.crop_imm(x, y, w, h).to_rgb8();
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(crop)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| format!("crop png: {e}"))?;
    let otp = OtpImage::from_png_data(png).map_err(|e| format!("from_png_data: {e}"))?;

    let name = format!("Fig{idx}");
    page.add_image(name.clone(), otp);
    // PDF bottom-left y of the region's lower edge.
    let draw_y = (spec.height - y1).max(0.0);
    page.draw_image(&name, x0, draw_y, w as f64, h as f64)
        .map_err(|e| format!("draw_image: {e}"))?;
    Ok(true)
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
