//! End-to-end of the base families + the catalogue and sealing rules.
//!
//! The assertions that hold today: the catalogue lists only buildable cells,
//! every cell names its corpus-model claim, the retired image-only cell is not
//! advertised, and both base families (`text-page` via oxidize-pdf,
//! `foreign-text-page` via reportlab) turn a known pagespec into a PDF whose
//! content layer carries the exact ground-truth strings. The text-layer truth
//! is verified by the INDEPENDENT oracle (pdfplumber), never via oxidize-pdf's
//! own extractor — the library under test never certifies its own fixture.

use oxidize_pdf_corpusgen::cells;
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Test fixture directory that cleans itself up on every exit path, including
/// assertion panics (unlike a trailing `remove_dir_all` that panics skip).
/// Unique per invocation: tests run in parallel inside one process, so PID
/// alone is not enough to keep their fixtures apart.
struct TempDirGuard(std::path::PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let pid = std::process::id();
        loop {
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("{}-{}-{}", prefix, pid, seq));
            match std::fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("temp dir: {e}"),
            }
        }
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn tiny_spec() -> serde_json::Value {
    serde_json::json!({
        "page_id": "synthetic-receipt",
        "width": 300.0,
        "height": 400.0,
        "blocks": [
            { "order": 0, "kind": "title", "bbox": [20.0, 20.0, 160.0, 40.0], "text": "ACME CAFE" },
            { "order": 1, "kind": "text", "bbox": [20.0, 360.0, 180.0, 378.0], "text": "Total 12.50" }
        ]
    })
}

#[test]
fn catalogue_lists_only_buildable_cells() {
    assert!(!cells::CELLS.is_empty(), "at least one cell is implemented");
    for cell in cells::CELLS {
        assert!(!cell.id.is_empty() && !cell.version.is_empty());
        assert!(
            !cell.justification.is_empty(),
            "cell {} must state the capability it stresses",
            cell.id
        );
        assert!(
            !cell.accepts.is_empty(),
            "cell {} must declare its input shape",
            cell.id
        );
        assert!(
            matches!(cell.claim, "C1" | "C2" | "C3"),
            "cell {} must carry a corpus-model claim",
            cell.id
        );
        // Every id must be either a defect-able base, a container variant, or a
        // defect cell.
        assert!(
            cells::BASE_IDS.contains(&cell.id)
                || cells::CONTAINER_VARIANTS.contains(&cell.id)
                || cell.claim == "C3",
            "cell {} is neither base, variant, nor defect",
            cell.id
        );
        if cells::CONTAINER_VARIANTS.contains(&cell.id) {
            assert_eq!(cell.claim, "C1", "container variants stay in the C1 family");
            assert!(
                !cells::BASE_IDS.contains(&cell.id),
                "container variants do not carry defects (one axis per cell)"
            );
        }
    }
    assert!(
        cells::lookup("jpeg-image-page").is_none(),
        "the retired image-only cell must not be re-advertised"
    );
    for base in cells::BASE_IDS {
        assert!(
            cells::CELLS.iter().any(|c| c.id == *base),
            "faithful base {base} is in the catalogue"
        );
    }
}

#[test]
fn unknown_cell_reports_honestly() {
    let cell = cells::Cell {
        id: "not-a-real-cell",
        version: "0",
        accepts: &["pagespec-json"],
        claim: "C1",
        justification: "temporary: exercises the honest not-implemented path",
    };
    let err = cells::generate(&cell, b"{}").expect_err("unimplemented cells must be rejected");
    assert!(err.contains("not implemented"), "unexpected error: {err}");
}

#[test]
fn text_page_embeds_the_known_strings() {
    // Generation needs the pinned embedded font; skip if not materialized
    // (same "absent corpus -> skip gracefully" contract as the T3/T7 corpus
    // tests). Run `bash fonts/download.sh` to exercise it.
    if !cells::font_is_available() {
        eprintln!("SKIP: pinned font absent (run fonts/download.sh)");
        return;
    }
    let source = serde_json::to_vec(&tiny_spec()).expect("serialize pagespec");
    let cell = cells::lookup("text-page").expect("text-page exists");

    let art = cells::generate(cell, &source).expect("generate");
    assert_eq!(art.producer.tool, "oxidize-pdf");
    assert!(!art.producer.version.is_empty());
    assert_eq!(art.mutation, None);
    let pdf = art.bytes;
    assert!(pdf.starts_with(b"%PDF"), "output is a PDF");
    let text = String::from_utf8_lossy(&pdf);
    // A real embedded font (extractable): Type0 + a ToUnicode CMap + an embedded
    // font program, not a base-14 reference.
    assert!(
        text.contains("/Type0") && text.contains("/ToUnicode"),
        "font embedded with ToUnicode"
    );
    assert!(
        text.contains("/FontFile2") || text.contains("/FontFile3"),
        "font program embedded"
    );
    // Content preservation: the embedded-font path writes code points as hex, so
    // each ground-truth string appears as its big-endian UTF-16BE hex.
    for expected in ["ACME CAFE", "Total 12.50"] {
        let hex = utf16be_hex(expected);
        assert!(
            text.contains(&hex),
            "block text {expected:?} (hex {hex}) must appear in the content stream"
        );
    }
}

#[test]
fn table_block_becomes_real_table_structure() {
    if !cells::font_is_available() {
        eprintln!("SKIP: pinned font absent (run fonts/download.sh)");
        return;
    }
    let spec = serde_json::json!({
        "page_id": "t", "width": 400.0, "height": 200.0,
        "blocks": [ { "order": 0, "kind": "table", "bbox": [20.0, 20.0, 380.0, 160.0],
            "html": "<table><tr><th>H1</th><th>H2</th></tr><tr><td>a</td><td>b</td></tr></table>" } ]
    });
    let cell = cells::lookup("text-page").expect("text-page exists");
    let art = cells::generate(cell, &serde_json::to_vec(&spec).unwrap()).expect("generate");
    let text = String::from_utf8_lossy(&art.bytes);
    // Real table: embedded font + drawn cell rectangles (`re`) + cell texts.
    assert!(text.contains("/Type0"), "table text uses the embedded font");
    assert!(
        text.contains(" re\n") || text.contains(" re "),
        "table draws cell rectangles"
    );
    for s in ["H1", "a", "b"] {
        assert!(text.contains(&utf16be_hex(s)), "cell text {s:?} present");
    }
}

#[test]
fn ragged_table_rows_are_normalized_for_the_writer() {
    // OmniDocBench p11 and 85 other GT pages have rows whose colspan sum is
    // smaller than the table width (spans / missing cells); oxidize-pdf's
    // Table::add_custom_row rejects them unless padded to a rectangular grid.
    if !cells::font_is_available() {
        eprintln!("SKIP: pinned font absent (run fonts/download.sh)");
        return;
    }
    let spec = serde_json::json!({
        "page_id": "t", "width": 400.0, "height": 200.0,
        "blocks": [ { "order": 0, "kind": "table", "bbox": [20.0, 20.0, 380.0, 160.0],
            "html": "<table><tr><td colspan=\"3\">wide</td></tr><tr><td>left</td><td>right</td></tr></table>" } ]
    });
    let cell = cells::lookup("text-page").expect("text-page exists");
    let art = cells::generate(cell, &serde_json::to_vec(&spec).unwrap())
        .expect("ragged table rows must be padded, not rejected");
    let text = String::from_utf8_lossy(&art.bytes);
    for s in ["wide", "left", "right"] {
        assert!(text.contains(&utf16be_hex(s)), "cell text {s:?} present");
    }
}

#[test]
fn figure_block_without_source_image_is_skipped_not_error() {
    // No CORPUSGEN_IMAGE_ROOT in the default test env: a content-less figure
    // block must not break generation (it is simply not drawn).
    let spec = serde_json::json!({
        "page_id": "nope-missing.png", "width": 100.0, "height": 100.0,
        "blocks": [ { "order": 0, "kind": "figure", "bbox": [10.0, 10.0, 90.0, 90.0] } ]
    });
    let cell = cells::lookup("text-page").expect("text-page exists");
    let res = cells::generate(cell, &serde_json::to_vec(&spec).unwrap());
    if cells::font_is_available() {
        assert!(
            res.is_ok(),
            "figure with no image must still generate: {res:?}"
        );
        assert!(res.unwrap().bytes.starts_with(b"%PDF"));
    }
}

/// Render a string as the hex code-point sequence oxidize-pdf emits for a
/// Unicode-keyed embedded font (BMP: 4 uppercase hex digits per char).
fn utf16be_hex(s: &str) -> String {
    s.chars().map(|c| format!("{:04X}", c as u32)).collect()
}

#[test]
#[ignore = "blocked on oxidizePdf#962: every public save path re-stamps ModDate with Utc::now(), so cross-run byte identity is not reachable via the API yet. Artifacts are still sealed once at generation (manifest binds their sha256). The foreign (reportlab) family IS byte-deterministic today — covered by foreign_base_is_byte_deterministic."]
fn regeneration_is_byte_deterministic() {
    if !cells::font_is_available() {
        eprintln!("SKIP: pinned font absent");
        return;
    }
    let source = serde_json::to_vec(&tiny_spec()).unwrap();
    let cell = cells::lookup("text-page").expect("text-page exists");
    let a = cells::generate(cell, &source).expect("generate a");
    let b = cells::generate(cell, &source).expect("generate b");
    assert_eq!(
        a.bytes, b.bytes,
        "generation must be byte-deterministic once #962 lands"
    );
}

// ---------------------------------------------------------------- foreign (C2)

fn foreign_ready() -> bool {
    if !cells::font_is_available() {
        eprintln!("SKIP: pinned font absent (run fonts/download.sh)");
        return false;
    }
    if !cells::venv_is_available() {
        eprintln!("SKIP: python toolchain absent (run tools/setup.sh)");
        return false;
    }
    true
}

#[test]
fn foreign_text_page_is_written_by_reportlab_and_type0_embedded() {
    if !foreign_ready() {
        return;
    }
    let source = serde_json::to_vec(&tiny_spec()).unwrap();
    let cell = cells::lookup("foreign-text-page").expect("foreign-text-page exists");
    let art = cells::generate(cell, &source).expect("generate foreign");
    assert_eq!(art.producer.tool, "reportlab");
    assert!(!art.producer.version.is_empty());
    assert_eq!(art.mutation, None);
    assert!(art.bytes.starts_with(b"%PDF"), "output is a PDF");
    let text = String::from_utf8_lossy(&art.bytes);
    // Producer-dialect proof: for the same ASCII content reportlab chooses a
    // SIMPLE embedded TrueType face (/Subtype /TrueType + byte encoding +
    // /ToUnicode + /FontFile2), where oxidize-pdf writes /Type0 /Identity-H.
    // The corpus measures oxidize-pdf against both idioms.
    assert!(
        text.contains("/Subtype /TrueType")
            && text.contains("/ToUnicode")
            && text.contains("/FontFile2"),
        "reportlab embeds its own simple-TrueType dialect"
    );
    assert!(
        !text.contains("/Type0"),
        "ASCII must NOT come out as Type0 — that would be the oxidize-pdf dialect"
    );
}

#[test]
fn foreign_base_is_byte_deterministic() {
    // The C2 family is the determinism showcase that oxidize-pdf bases cannot
    // be until #962 lands: reportlab invariant mode pins date + ID.
    if !foreign_ready() {
        return;
    }
    let source = serde_json::to_vec(&tiny_spec()).unwrap();
    let cell = cells::lookup("foreign-text-page").expect("foreign-text-page exists");
    let a = cells::generate(cell, &source).expect("generate a");
    let b = cells::generate(cell, &source).expect("generate b");
    assert_eq!(
        a.bytes, b.bytes,
        "foreign base must be byte-identical across runs"
    );
}

#[test]
fn foreign_defect_cell_mutates_only_the_container() {
    if !foreign_ready() {
        return;
    }
    let source = serde_json::to_vec(&tiny_spec()).unwrap();
    let base = cells::lookup("foreign-text-page").unwrap();
    let defect = cells::lookup("foreign-text-page-truncated").unwrap();
    let clean = cells::generate(base, &source).expect("base");
    let bad = cells::generate(defect, &source).expect("defect");
    assert_eq!(
        bad.producer.tool, "reportlab",
        "producer is the base's writer"
    );
    assert_eq!(bad.mutation.as_deref(), Some("truncated"));
    assert!(bad.bytes.len() < clean.bytes.len(), "tail was cut");
    assert!(
        clean.bytes[..bad.bytes.len()] == bad.bytes[..],
        "only the tail was removed — embedded streams intact"
    );
}

#[test]
fn independent_oracle_passes_on_both_clean_bases() {
    // Rule 4 in force: a third codebase (pdfminer, via pdfplumber) must recover
    // each clean base's text layer against the pagespec — including the PDF
    // that corpusgen itself wrote with oxidize-pdf.
    if !foreign_ready() {
        return;
    }
    for id in ["text-page", "foreign-text-page"] {
        let cell = cells::lookup(id).expect("base cell exists");
        let source = serde_json::to_vec(&tiny_spec()).unwrap();
        let art = cells::generate(cell, &source).expect("generate");
        let verdict = oracle_verdict(&art.bytes, &tiny_spec());
        assert!(
            verdict["passed"].as_bool().unwrap_or(false),
            "oracle must pass {id}: {}",
            verdict["detail"].as_str().unwrap_or("?")
        );
    }
}

#[test]
fn foreign_multiline_block_passes_independent_oracle() {
    // OmniDocBench p732 exposed reportlab drawString passing embedded '\n'
    // into a Tj string: pdfplumber recovered it as NUL and broke GT truth.
    if !foreign_ready() {
        return;
    }
    let mut spec = tiny_spec();
    spec["blocks"][1]["text"] =
        serde_json::json!("·First line of a multi-line block.\n·Second line of the same block.");
    let cell = cells::lookup("foreign-text-page").expect("foreign-text-page exists");
    let art = cells::generate(cell, &serde_json::to_vec(&spec).unwrap()).expect("generate");
    let verdict = oracle_verdict(&art.bytes, &spec);
    assert!(
        verdict["passed"].as_bool().unwrap_or(false),
        "oracle must pass multi-line foreign text: {}",
        verdict["detail"].as_str().unwrap_or("?")
    );
}

#[test]
fn long_block_is_scaled_to_fit_its_available_width() {
    // OmniDocBench GT blocks near the right page edge can hold much more text
    // than fits at the nominal box font size. Without scaling, pdfplumber clips
    // the overflowing tail and the independent oracle fails on both producers.
    if !foreign_ready() {
        return;
    }
    let mut spec = tiny_spec();
    spec["width"] = serde_json::json!(200.0);
    spec["height"] = serde_json::json!(200.0);
    spec["blocks"] = serde_json::json!([
        { "order": 0, "kind": "text", "bbox": [150.0, 10.0, 196.0, 40.0],
          "text": "中文长文本块靠右边缘必须缩放以完整提取" }
    ]);
    for id in ["text-page", "foreign-text-page"] {
        let cell = cells::lookup(id).expect("base cell exists");
        let art = cells::generate(cell, &serde_json::to_vec(&spec).unwrap()).expect("generate");
        let verdict = oracle_verdict(&art.bytes, &spec);
        assert!(
            verdict["passed"].as_bool().unwrap_or(false),
            "oracle must recover the scaled block in {id}: {}",
            verdict["detail"].as_str().unwrap_or("?")
        );
    }
}

#[test]
fn oracle_decodes_html_entities_in_table_cells() {
    // OmniDocBench table HTML carries entities (&gt;, &amp;, &#x27;) which both
    // producers decode to visible characters; the oracle must compare against
    // that same visible text rather than the raw entity spelling.
    if !foreign_ready() {
        return;
    }
    let mut spec = tiny_spec();
    spec["blocks"] = serde_json::json!([
        { "order": 0, "kind": "table", "bbox": [20.0, 20.0, 180.0, 60.0],
          "html": "<table><tr><td>t &gt; 0</td><td>A &amp; B</td></tr></table>" }
    ]);
    for id in ["text-page", "foreign-text-page"] {
        let cell = cells::lookup(id).expect("base cell exists");
        let art = cells::generate(cell, &serde_json::to_vec(&spec).unwrap()).expect("generate");
        let verdict = oracle_verdict(&art.bytes, &spec);
        assert!(
            verdict["passed"].as_bool().unwrap_or(false),
            "oracle must decode HTML entities in {id}: {}",
            verdict["detail"].as_str().unwrap_or("?")
        );
    }
}

#[test]
fn adjacent_columns_do_not_interleave() {
    // Scaling to the page right edge is not enough: two narrow columns whose
    // runs cross their bboxes get interleaved by pdfplumber's line grouping.
    // Each block must fit its own box width (the column boundary).
    if !foreign_ready() {
        return;
    }
    let mut spec = tiny_spec();
    spec["width"] = serde_json::json!(200.0);
    spec["height"] = serde_json::json!(100.0);
    spec["blocks"] = serde_json::json!([
        { "order": 0, "kind": "text", "bbox": [10.0, 10.0, 60.0, 40.0],
          "text": "左列中文长文本块不能越界到右列" },
        { "order": 1, "kind": "text", "bbox": [70.0, 10.0, 120.0, 40.0],
          "text": "右列中文长文本块不能越界到左列" }
    ]);
    for id in ["text-page", "foreign-text-page"] {
        let cell = cells::lookup(id).expect("base cell exists");
        let art = cells::generate(cell, &serde_json::to_vec(&spec).unwrap()).expect("generate");
        let verdict = oracle_verdict(&art.bytes, &spec);
        assert!(
            verdict["passed"].as_bool().unwrap_or(false),
            "oracle must keep both columns separate in {id}: {}",
            verdict["detail"].as_str().unwrap_or("?")
        );
    }
}

#[test]
fn container_form_variants_emit_their_structure() {
    // One WriterConfig axis per cell, asserted byte-level, with the classic
    // baseline as the negative control (measured: the baseline carries no
    // /Type /XRef, no /ObjStm, and only the font/image Flate streams).
    if !cells::font_is_available() {
        eprintln!("SKIP: pinned font absent (run fonts/download.sh)");
        return;
    }
    let source = serde_json::to_vec(&tiny_spec()).unwrap();
    let generate = |id: &str| {
        cells::generate(cells::lookup(id).expect(id), &source)
            .expect("generate")
            .bytes
    };

    let baseline = String::from_utf8_lossy(&generate("text-page")).into_owned();
    assert!(
        !baseline.contains("/Type /XRef"),
        "baseline uses classic xref"
    );
    assert!(
        !baseline.contains("/ObjStm"),
        "baseline has no object streams"
    );
    let baseline_flate = baseline.matches("/FlateDecode").count();

    let xref = String::from_utf8_lossy(&generate("text-page-xref-stream")).into_owned();
    assert!(
        xref.contains("/Type /XRef"),
        "xref-stream cell must write a /Type /XRef stream"
    );

    let objst = String::from_utf8_lossy(&generate("text-page-modern")).into_owned();
    assert!(
        objst.contains("/Type /ObjStm") && objst.contains("/Type /XRef"),
        "modern cell must write both /Type /ObjStm and /Type /XRef"
    );

    let comp = String::from_utf8_lossy(&generate("text-page-compressed")).into_owned();
    assert!(
        comp.matches("/FlateDecode").count() > baseline_flate,
        "compressed cell must add Flate streams beyond the baseline's font/image ones"
    );
    // Content moved INSIDE the compressed stream: the raw UTF-16BE hex text
    // run is gone from the bytes (recoverability is what the oracle proves).
    assert!(
        !comp.contains(&utf16be_hex("ACME CAFE")),
        "content stream is no longer plaintext"
    );
}

#[test]
fn independent_oracle_passes_on_container_variants() {
    // The container form must not change the extraction truth: pdfplumber
    // reads xref streams, object streams and Flate content streams and must
    // still recover the pagespec. A failure here is a real corpus defect.
    if !foreign_ready() {
        return;
    }
    for id in [
        "text-page-xref-stream",
        "text-page-modern",
        "text-page-compressed",
    ] {
        let cell = cells::lookup(id).expect(id);
        let source = serde_json::to_vec(&tiny_spec()).unwrap();
        let art = cells::generate(cell, &source).expect("generate");
        let verdict = oracle_verdict(&art.bytes, &tiny_spec());
        assert!(
            verdict["passed"].as_bool().unwrap_or(false),
            "oracle must pass {id}: {}",
            verdict["detail"].as_str().unwrap_or("?")
        );
    }
}

/// Run the pinned pdfplumber sidecar over bytes + pagespec, returning the
/// JSON verdict.
fn oracle_verdict(pdf: &[u8], spec: &serde_json::Value) -> serde_json::Value {
    let dir = TempDirGuard::new("corpusgen-oracle");
    let pdf_path = dir.path().join("document.pdf");
    let spec_path = dir.path().join("page.json");
    std::fs::write(&pdf_path, pdf).expect("write pdf");
    std::fs::write(&spec_path, serde_json::to_vec(spec).unwrap()).expect("write spec");
    let out = std::process::Command::new(cells::venv_python().unwrap())
        .arg(cells::repo_path("tools/oracle_pdfplumber.py"))
        .arg(&pdf_path)
        .arg(&spec_path)
        .output()
        .expect("oracle sidecar runs");
    assert!(
        out.status.success(),
        "oracle could not run: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("oracle JSON verdict")
}

#[test]
fn empty_pagespec_is_rejected() {
    // A page with no content is the retired image-only failure in disguise.
    let bad = br#"{"page_id":"x","width":100.0,"height":100.0,"blocks":[]}"#;
    let cell = cells::lookup("text-page").expect("text-page exists");
    let err = cells::generate(cell, bad).expect_err("empty is rejected");
    assert!(err.contains("no text blocks"), "unexpected error: {err}");
    // The foreign family validates the same contract before spawning anything.
    let fcell = cells::lookup("foreign-text-page").expect("foreign cell exists");
    let ferr = cells::generate(fcell, bad).expect_err("empty is rejected for foreign too");
    assert!(ferr.contains("no text blocks"), "unexpected error: {ferr}");
}

#[test]
fn manifest_roundtrips_and_verifies() {
    use oxidize_pdf_corpusgen::manifest::{
        hex_sha256, FileRef, Manifest, Producer, SourceRef, SCHEMA,
    };

    let dir = TempDirGuard::new("corpusgen-test");
    let pdf = b"%PDF-1.4 stub for manifest test";
    std::fs::write(dir.path().join("document.pdf"), pdf).expect("write stub");

    let manifest = Manifest {
        schema: SCHEMA.to_string(),
        generator: "oxidize-pdf-corpusgen".into(),
        generator_version: "0.1.0".into(),
        cell: "foreign-text-page-truncated".into(),
        cell_version: "0".into(),
        claim: "C3".into(),
        created_utc: "2026-01-01T00:00:00+00:00".into(),
        pinned_pdf_date: Some(cells::PRODUCER_PINNED_DATE.into()),
        source: SourceRef {
            sha256: hex_sha256(b"source"),
            size: 6,
            path: Some("/outside/git/page.json".into()),
        },
        producer: Producer {
            tool: "reportlab".into(),
            version: "5.2.0".into(),
        },
        mutation: Some("truncated".into()),
        requirements_sha256: Some(hex_sha256(b"requirements")),
        outputs: vec![FileRef {
            path: "document.pdf".into(),
            size: pdf.len() as u64,
            sha256: hex_sha256(pdf),
        }],
        oracles: vec![],
    };
    manifest.write(dir.path()).expect("write manifest");

    let read = Manifest::read(dir.path()).expect("manifest parses and schema matches");
    assert_eq!(read.producer.tool, "reportlab");
    assert_eq!(read.mutation.as_deref(), Some("truncated"));
    assert!(
        read.verify_outputs(dir.path()).is_empty(),
        "sealed output must be intact"
    );

    // Tamper detection: flipping bytes breaks the recorded sha256.
    std::fs::write(dir.path().join("document.pdf"), b"%PDF-1.4 tampered!!!").expect("tamper");
    let problems = read.verify_outputs(dir.path());
    assert_eq!(problems.len(), 1, "tampered output must be flagged once");
}

#[test]
fn v0_manifests_are_rejected_honestly() {
    let dir = TempDirGuard::new("corpusgen-v0");
    std::fs::write(
        dir.path().join("manifest.json"),
        br#"{"schema":"oxidize-pdf-corpusgen/manifest/v0"}"#,
    )
    .expect("write");
    let err = oxidize_pdf_corpusgen::manifest::Manifest::read(dir.path())
        .expect_err("v0 must not be silently accepted");
    assert!(err.contains("manifest/v0"), "unexpected error: {err}");
}
