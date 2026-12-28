//! The cell catalogue.
//!
//! A *cell* is one fully specified recipe: (source document × content
//! reconstruction × **base producer** × container / defect choices) → one
//! synthetic PDF artifact class. This module only ever lists cells the tool
//! can actually build right now; unimplemented axes live in the README
//! roadmap, never as code variants (an advertised option without an
//! implementation is the exact failure mode retired from oxidize-pdf in
//! #903/#931).
//!
//! Each cell carries its corpus-model claim (`docs/corpus-model.md`):
//! C1 = internal consistency (base written by oxidize-pdf itself),
//! C2 = producer robustness (base written by an independent producer),
//! C3 = container recovery (a deterministic mutation over a faithful base).
//!
//! The original `jpeg-image-page` cell (an image-only page with a byte-
//! passthrough image XObject) was **retired**: oxidize-pdf is an extraction
//! library, not an OCR engine, so an image-only PDF yields no text and exercises
//! no extraction path. `text-page` does the opposite — it reconstructs the
//! document's known content as a real, *embedded-font* text layer the parser can
//! recover.
use crate::defect::Defect;
use crate::html_table;
use crate::manifest::{hex_sha256, Producer};
use crate::pagespec::{Kind, PageSpec};
use image::GenericImageView;
use oxidize_pdf::text::{Table, TableCell, TableOptions};
use oxidize_pdf::{Document, Font, Image as OtpImage, Page};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy)]
pub struct Cell {
    pub id: &'static str,
    pub version: &'static str,
    /// Source material this cell accepts (a normalized shape, not a corpus codec).
    pub accepts: &'static [&'static str],
    /// Corpus-model claim served by this cell's artifacts (C1 | C2 | C3).
    pub claim: &'static str,
    /// Why this cell exists, tied to a named extraction/recovery capability of
    /// oxidize-pdf (the rule: no axis without evidence).
    pub justification: &'static str,
}

/// Faithful-base cell ids eligible to carry defect mutations. Every defect
/// cell is `"<base>-<defect suffix>"` over one of these, so the C3 axis is
/// reproducible on every producer family, never on one.
pub const BASE_IDS: &[&str] = &["text-page", "foreign-text-page"];

/// C1 container-form variants: same faithful content through the oxidize-pdf
/// writer, one `WriterConfig` axis moved per cell (docs/corpus-model.md —
/// container axis, evidence: oxidize-pdf `parser/xref.rs`,
/// `parser/object_stream.rs`, and the `FlateDecode` stream path).
pub const CONTAINER_VARIANTS: &[&str] = &[
    "text-page-xref-stream",
    "text-page-modern",
    "text-page-compressed",
];

/// Implemented cells. Each addition must carry a justification naming the
/// extraction or recovery branch it stresses and the real document need behind
/// it.
pub const CELLS: &[Cell] = &[
    Cell {
        id: "text-page",
        version: "0",
        accepts: &["pagespec-json"],
        claim: "C1",
        justification: "C1 baseline: a document's known text laid as a real \
            embedded-font text layer (tables as structure, equations/figures as \
            image crops) by the oxidize-pdf writer itself — proves the library \
            round-trips what it writes; reference point for every axis (evidence: \
            #948 documents that exist only as images).",
    },
    Cell {
        id: "foreign-text-page",
        version: "0",
        claim: "C2",
        accepts: &["pagespec-json"],
        justification: "C2 baseline: the same pagespec rendered by an INDEPENDENT \
            producer (reportlab: own TTFont subsetter, own /Type0 + /ToUnicode \
            emitter, own content-stream idiom) — so extraction scores no longer \
            measure only oxidize-pdf reading its own dialect (evidence: \
            docs/corpus-model.md circularity analysis).",
    },
    Cell {
        id: "text-page-missing-eof",
        version: "0",
        accepts: &["pagespec-json"],
        claim: "C3",
        justification: "defect axis over a C1 base: faithful page with the trailing \
            startxref/%%EOF removed, stressing oxidize-pdf MissingEOF recovery \
            (FixStructure).",
    },
    Cell {
        id: "text-page-truncated",
        version: "0",
        accepts: &["pagespec-json"],
        claim: "C3",
        justification: "defect axis over a C1 base: faithful page cut mid-trailer, \
            stressing TruncatedFile recovery (ExtractContent).",
    },
    Cell {
        id: "text-page-corrupt-xref",
        version: "0",
        accepts: &["pagespec-json"],
        claim: "C3",
        justification: "defect axis over a C1 base: faithful page with an invalid \
            startxref offset, stressing CorruptXRef recovery (RebuildXRef).",
    },
    Cell {
        id: "text-page-invalid-header",
        version: "0",
        accepts: &["pagespec-json"],
        claim: "C3",
        justification: "defect axis over a C1 base: faithful page with a broken \
            %PDF signature, stressing InvalidHeader recovery (FixStructure).",
    },
    Cell {
        id: "foreign-text-page-missing-eof",
        version: "0",
        accepts: &["pagespec-json"],
        claim: "C3",
        justification: "defect axis over a C2 base: reportlab-rendered page with \
            the trailing startxref/%%EOF removed — recovery must not depend on \
            the producer's structural dialect (MissingEOF / FixStructure).",
    },
    Cell {
        id: "foreign-text-page-truncated",
        version: "0",
        accepts: &["pagespec-json"],
        claim: "C3",
        justification: "defect axis over a C2 base: reportlab-rendered page cut \
            mid-trailer (TruncatedFile / ExtractContent).",
    },
    Cell {
        id: "foreign-text-page-corrupt-xref",
        version: "0",
        accepts: &["pagespec-json"],
        claim: "C3",
        justification: "defect axis over a C2 base: reportlab-rendered page with \
            an invalid startxref offset (CorruptXRef / RebuildXRef).",
    },
    Cell {
        id: "foreign-text-page-invalid-header",
        version: "0",
        accepts: &["pagespec-json"],
        claim: "C3",
        justification: "defect axis over a C2 base: reportlab-rendered page with \
            a broken %PDF signature (InvalidHeader / FixStructure).",
    },
    Cell {
        id: "text-page-xref-stream",
        version: "0",
        accepts: &["pagespec-json"],
        claim: "C1",
        justification: "container-form axis: same faithful page written with \
            `use_xref_streams` — stresses the parser's cross-reference STREAM \
            branch (`/Type /XRef`, oxidize-pdf parser/xref.rs), absent from the \
            classic-table baseline.",
    },
    Cell {
        id: "text-page-modern",
        version: "0",
        accepts: &["pagespec-json"],
        claim: "C1",
        justification: "container-form axis: same faithful page through \
            `WriterConfig::modern()` — `/Type /XRef` streams + `/ObjStm` object \
            streams + Flate content (PDF 1.5), the container shape of most \
            modern producers; stresses oxidize-pdf parser/xref.rs + \
            parser/object_stream.rs jointly. (Measured 2026-12-24: \
            `use_object_streams` ALONE over a classic xref table produces a \
            file even qpdf cannot open — no /Root — so the object-stream \
            coverage rides the modern combination, not the single flag.)",
    },
    Cell {
        id: "text-page-compressed",
        version: "0",
        accepts: &["pagespec-json"],
        claim: "C1",
        justification: "container-form axis: same faithful page with \
            `compress_streams` — content streams under `/FlateDecode`, the form \
            nearly all real-world PDFs use; the baseline emits them uncompressed \
            on purpose, so this path was untested on the oxidize-pdf dialect.",
    },
];

pub fn lookup(id: &str) -> Option<&'static Cell> {
    CELLS.iter().find(|c| c.id == id)
}

/// The fixed logical PDF date pinned into every generated document so byte
/// output is reproducible across runs; the wall clock of the run is recorded
/// separately in the manifest.
pub const PINNED_PDF_DATE: &str = "2026-01-01T00:00:00+00:00";

/// reportlab's `rl_config.invariant` mode pins its document timestamp to
/// D:20000101000000+00'00' — the foreign bases are byte-deterministic across
/// runs (unlike oxidize-pdf bases, blocked by #962). Recorded in the manifest.
pub const PRODUCER_PINNED_DATE: &str = "2000-01-01T00:00:00+00:00";

/// One built artifact plus what the manifest must seal about its production.
#[derive(Debug)]
pub struct Artifact {
    pub bytes: Vec<u8>,
    /// Producer of the BASE bytes (a defect's mutation does not change who
    /// wrote the content — recorded separately in `mutation`).
    pub producer: Producer,
    pub mutation: Option<String>,
    pub pinned_pdf_date: &'static str,
}

/// Build the cell artifact from the source document: faithful base, then the
/// cell's single deterministic container mutation (defect cells).
pub fn generate(cell: &Cell, source: &[u8]) -> Result<Artifact, String> {
    let (base_id, defect) = resolve(cell.id)?;
    let (mut bytes, producer, pinned) = match base_id {
        "text-page" => build_text_page(source, classic_writer_config())?,
        "text-page-xref-stream" => build_text_page(
            source,
            oxidize_pdf::writer::WriterConfig {
                use_xref_streams: true,
                ..classic_writer_config()
            },
        )?,
        "text-page-modern" => build_text_page(
            source,
            oxidize_pdf::writer::WriterConfig {
                use_xref_streams: true,
                use_object_streams: true,
                compress_streams: true,
                pdf_version: "1.5".to_string(),
                ..classic_writer_config()
            },
        )?,
        "text-page-compressed" => build_text_page(
            source,
            oxidize_pdf::writer::WriterConfig {
                compress_streams: true,
                ..classic_writer_config()
            },
        )?,
        "foreign-text-page" => build_reportlab_page(source)?,
        other => return Err(format!("cell {other} is not implemented")),
    };
    let mutation = defect.map(|d| {
        bytes = d.apply(&bytes);
        d.suffix().to_string()
    });
    Ok(Artifact {
        bytes,
        producer,
        mutation,
        pinned_pdf_date: pinned,
    })
}

/// Map a cell id to (base builder id, optional defect). Unknown ids are
/// reported as not implemented — the catalogue rule. Container variants are
/// bases in their own right but do not carry defects (one axis per cell: a
/// mutation over a non-default container would attribute the failure to
/// neither).
fn resolve(cell_id: &str) -> Result<(&'static str, Option<Defect>), String> {
    if BASE_IDS.contains(&cell_id) || CONTAINER_VARIANTS.contains(&cell_id) {
        let base = (BASE_IDS.iter().chain(CONTAINER_VARIANTS.iter()))
            .find(|b| **b == cell_id)
            .copied()
            .unwrap();
        return Ok((base, None));
    }
    if let Some((base, defect)) = Defect::from_cell(cell_id, BASE_IDS) {
        return Ok((base, Some(defect)));
    }
    Err(format!("cell {cell_id} is not implemented"))
}

/// Whether the pinned embedded font is materialized (used by tests to skip
/// generation when the font has not been downloaded).
pub fn font_is_available() -> bool {
    font_path().is_file()
}

/// Whether the pinned Python toolchain (reportlab producer + pdfplumber
/// oracle) is materialized; tests skip — never fake-pass — without it.
pub fn venv_is_available() -> bool {
    venv_python().is_some()
}

/// sha256 of `tools/requirements.txt` (the pinned sidecar toolchain closure),
/// recorded in every manifest so a rerun can prove it used the same tools.
pub fn requirements_sha256() -> Option<String> {
    let bytes = std::fs::read(repo_path("tools/requirements.txt")).ok()?;
    Some(hex_sha256(&bytes))
}

pub fn venv_python() -> Option<PathBuf> {
    let p = repo_path("tools/.venv/bin/python");
    p.is_file().then_some(p)
}

/// Repo-rooted path (the tool's own files, never output trees).
pub fn repo_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel)
}

/// Resolve the pinned font to embed: `CORPUSGEN_FONT` if set, else the
/// download.sh-materialized `fonts/files/NotoSansSC.ttf`. Font bytes are never
/// committed (README rule 1); run `bash fonts/download.sh` first.
fn font_path() -> PathBuf {
    if let Ok(p) = std::env::var("CORPUSGEN_FONT") {
        return PathBuf::from(p);
    }
    repo_path("fonts/files/NotoSansSC.ttf")
}

fn missing_font_error(path: &Path) -> String {
    format!(
        "embedded font not found at {} — run `bash fonts/download.sh` \
         (or set CORPUSGEN_FONT to a TTF)",
        path.display()
    )
}

/// The writer configuration of the faithful `text-page` baseline: uncompressed
/// content streams so the layout is directly verifiable; container-form
/// variants flip exactly one field of this.
fn classic_writer_config() -> oxidize_pdf::writer::WriterConfig {
    oxidize_pdf::writer::WriterConfig {
        compress_streams: false,
        ..Default::default()
    }
}

/// text-page v0: place each block's content as live text, in reading order, with
/// a pinned real font embedded (`/Type0` + `/ToUnicode`, so it is extractable).
/// Full fidelity (script-specific fonts, tables rebuilt as structure, equations
/// rendered) is the roadmap; this lays the extractable baseline faithfully.
fn build_text_page(
    source: &[u8],
    config: oxidize_pdf::writer::WriterConfig,
) -> Result<(Vec<u8>, Producer, &'static str), String> {
    let spec = PageSpec::from_json(source)?;

    let path = font_path();
    let font = std::fs::read(&path).map_err(|_| missing_font_error(&path))?;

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
        let content = block_content(block);
        let Some(content) = content else { continue };
        let avail_w = (block.bbox[2] - block.bbox[0]).min(spec.width - block.bbox[0]) - 4.0;
        let (fs, line) =
            crate::layout::fit_single_line(&content, avail_w, PageSpec::font_size(&block.bbox));
        let y = spec.height - block.bbox[3] + 2.0;
        page.text()
            .set_font(Font::Custom("CellFont".into()), fs)
            .at(block.bbox[0], y.max(0.0))
            .write(&line)
            .map_err(|e| format!("write: {e}"))?;
    }
    doc.add_page(page);

    // Content-stream encoding is decided by the caller's config (the baseline
    // keeps streams uncompressed so the layout is directly verifiable).
    let bytes = doc
        .to_bytes_with_config(config)
        .map_err(|e| format!("save: {e}"))?;
    Ok((
        bytes,
        Producer {
            tool: "oxidize-pdf".into(),
            version: oxidize_pdf::VERSION.into(),
        },
        PINNED_PDF_DATE,
    ))
}

/// foreign-text-page v0 (C2): the same pagespec rendered by reportlab through
/// the pinned venv sidecar. The Rust side validates the pagespec contract and
/// passes it on stdin; the sidecar answers with PDF bytes on stdout and a
/// single-line producer/version meta JSON on stderr.
fn build_reportlab_page(source: &[u8]) -> Result<(Vec<u8>, Producer, &'static str), String> {
    // Validate the contract BEFORE spawning: the sidecar must never see a
    // malformed spec, and error wording stays identical across producers.
    PageSpec::from_json(source)?;

    let path = font_path();
    if !path.is_file() {
        return Err(missing_font_error(&path));
    }
    let python = venv_python().ok_or_else(|| {
        "python toolchain not materialized — run `bash tools/setup.sh`".to_string()
    })?;

    let mut child = Command::new(&python)
        .arg(repo_path("tools/render_reportlab.py"))
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn reportlab sidecar: {e}"))?;
    child
        .stdin
        .take()
        .expect("stdin piped")
        .write_all(source)
        .map_err(|e| format!("sidecar stdin: {e}"))?;
    let out = child
        .wait_with_output()
        .map_err(|e| format!("sidecar wait: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail = err.trim().lines().last().unwrap_or("no stderr");
        return Err(format!(
            "reportlab sidecar failed (exit {:?}): {tail}",
            out.status.code()
        ));
    }
    // The sidecar may emit Python warnings (e.g. PIL DecompressionBombWarning
    // on large OmniDocBench pages) before its single-line JSON meta record.
    let meta_line = String::from_utf8_lossy(&out.stderr)
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .to_string();
    let meta: serde_json::Value =
        serde_json::from_str(&meta_line).map_err(|e| format!("sidecar meta unparseable: {e}"))?;
    let producer = Producer {
        tool: meta["producer"]
            .as_str()
            .ok_or("sidecar meta missing producer")?
            .to_string(),
        version: meta["version"]
            .as_str()
            .ok_or("sidecar meta missing version")?
            .to_string(),
    };
    Ok((out.stdout, producer, PRODUCER_PINNED_DATE))
}

/// The visible text a block contributes (trim + emptiness filter applied).
fn block_content(block: &crate::pagespec::Block) -> Option<String> {
    block
        .text
        .as_deref()
        .or(block.latex.as_deref())
        .map(str::to_string)
        .or_else(|| block.html.as_deref().map(strip_html))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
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

    let width = parsed.num_columns();
    // oxidize-pdf requires every row's colspan sum to equal the table width;
    // OmniDocBench HTML frequently has ragged rows and spans. Normalize to a
    // rectangular grid (same placement rule as tools/render_reportlab.py):
    // each cell takes the next free column, span footprints are marked occupied,
    // and empty cells fill the remaining slots.
    let mut occupied = vec![vec![false; width]; n_rows];
    let mut grid = vec![vec![String::new(); width]; n_rows];
    for (r, row) in parsed.rows.iter().enumerate() {
        let mut col = 0;
        for c in &row.cells {
            let colspan = c.colspan.max(1);
            let rowspan = c.rowspan.max(1);
            while col < width && occupied[r][col] {
                col += 1;
            }
            if col >= width {
                break;
            }
            for dr in 0..rowspan.min(n_rows - r) {
                for dc in 0..colspan.min(width - col) {
                    occupied[r + dr][col + dc] = true;
                }
            }
            grid[r][col] = c.text.clone();
            col += colspan;
        }
    }

    let rh = h / n_rows as f64;
    let cw = w / width as f64;
    // One font size for the whole table: every cell fits its equal-width column
    // as a single text run, so adjacent columns never overlap in extraction.
    let clean: Vec<Vec<String>> = grid
        .iter()
        .map(|row| row.iter().map(|t| crate::layout::single_line(t)).collect())
        .collect();
    let mut fs = rh.clamp(4.0, 18.0) * 0.7;
    while clean
        .iter()
        .flatten()
        .any(|t| crate::layout::approx_width(t, fs) > cw - 4.0)
        && fs > 0.5
    {
        fs = (fs * 0.9).max(0.5);
    }

    let mut table = Table::with_equal_columns(width, w);
    // Top-left of the box in PDF user space (y is up; the box y0 is measured
    // from the image top).
    table.set_position(x0, spec.height - y0);
    let opts = TableOptions {
        font: Font::Custom("CellFont".into()),
        font_size: fs,
        // Force the whole table into the box height so no row falls off-page.
        row_height: rh,
        ..Default::default()
    };
    table.set_options(opts);

    for row in &clean {
        let cells = row.iter().map(|t| TableCell::new(t.clone())).collect();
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
