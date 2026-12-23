//! End-to-end of the first content-reconstruction cell + the catalogue rules.
//!
//! The assertions that hold today: the catalogue lists only buildable cells;
//! the retired image-only cell is not advertised; and `text-page` turns a known
//! page-spec into a PDF whose content layer carries the exact ground-truth
//! strings (verified against the raw PDF bytes, not via oxidize-pdf's own
//! extractor — the library under test never certifies its own fixture).
//!
//! When cross-run byte-determinism becomes reachable, add here a `#[ignore]`d
//! regeneration check cross-referenced to oxidizePdf#962.

#[test]
fn catalogue_lists_only_buildable_cells() {
    assert!(
        !oxidize_pdf_corpusgen::cells::CELLS.is_empty(),
        "at least one cell is implemented"
    );
    for cell in oxidize_pdf_corpusgen::cells::CELLS {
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
    }
    assert!(
        oxidize_pdf_corpusgen::cells::lookup("jpeg-image-page").is_none(),
        "the retired image-only cell must not be re-advertised"
    );
}

#[test]
fn unknown_cell_reports_honestly() {
    let cell = oxidize_pdf_corpusgen::cells::Cell {
        id: "not-a-real-cell",
        version: "0",
        accepts: &["pagespec-json"],
        justification: "temporary: exercises the honest not-implemented path",
    };
    let err = oxidize_pdf_corpusgen::cells::generate(&cell, b"{}")
        .expect_err("unimplemented cells must be rejected");
    assert!(err.contains("not implemented"), "unexpected error: {err}");
}

#[test]
fn text_page_embeds_the_known_strings() {
    // Generation needs the pinned embedded font; skip if not materialized
    // (same "absent corpus -> skip gracefully" contract as the T3/T7 corpus
    // tests). Run `bash fonts/download.sh` to exercise it.
    if !oxidize_pdf_corpusgen::cells::font_is_available() {
        eprintln!("SKIP: pinned font absent (run fonts/download.sh)");
        return;
    }
    let spec = serde_json::json!({
        "page_id": "synthetic-receipt",
        "width": 300.0,
        "height": 400.0,
        "blocks": [
            { "order": 0, "kind": "title", "bbox": [20.0, 20.0, 160.0, 40.0], "text": "ACME CAFE" },
            { "order": 1, "kind": "text", "bbox": [20.0, 360.0, 180.0, 378.0], "text": "Total 12.50" }
        ]
    });
    let source = serde_json::to_vec(&spec).expect("serialize pagespec");
    let cell = oxidize_pdf_corpusgen::cells::lookup("text-page").expect("text-page exists");

    let pdf = oxidize_pdf_corpusgen::cells::generate(cell, &source).expect("generate");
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
    if !oxidize_pdf_corpusgen::cells::font_is_available() {
        eprintln!("SKIP: pinned font absent (run fonts/download.sh)");
        return;
    }
    let spec = serde_json::json!({
        "page_id": "t", "width": 400.0, "height": 200.0,
        "blocks": [ { "order": 0, "kind": "table", "bbox": [20.0, 20.0, 380.0, 160.0],
            "html": "<table><tr><th>H1</th><th>H2</th></tr><tr><td>a</td><td>b</td></tr></table>" } ]
    });
    let cell = oxidize_pdf_corpusgen::cells::lookup("text-page").expect("text-page exists");
    let pdf = oxidize_pdf_corpusgen::cells::generate(cell, &serde_json::to_vec(&spec).unwrap())
        .expect("generate");
    let text = String::from_utf8_lossy(&pdf);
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
fn figure_block_without_source_image_is_skipped_not_error() {
    // No CORPUSGEN_IMAGE_ROOT in the default test env: a content-less figure
    // block must not break generation (it is simply not drawn).
    let spec = serde_json::json!({
        "page_id": "nope-missing.png", "width": 100.0, "height": 100.0,
        "blocks": [ { "order": 0, "kind": "figure", "bbox": [10.0, 10.0, 90.0, 90.0] } ]
    });
    let cell = oxidize_pdf_corpusgen::cells::lookup("text-page").expect("text-page exists");
    let res = oxidize_pdf_corpusgen::cells::generate(cell, &serde_json::to_vec(&spec).unwrap());
    if oxidize_pdf_corpusgen::cells::font_is_available() {
        assert!(
            res.is_ok(),
            "figure with no image must still generate: {res:?}"
        );
        assert!(res.unwrap().starts_with(b"%PDF"));
    }
}

/// Render a string as the hex code-point sequence oxidize-pdf emits for a
/// Unicode-keyed embedded font (BMP: 4 uppercase hex digits per char).
fn utf16be_hex(s: &str) -> String {
    s.chars().map(|c| format!("{:04X}", c as u32)).collect()
}

#[test]
#[ignore = "blocked on oxidizePdf#962: every public save path re-stamps ModDate with Utc::now(), so cross-run byte identity is not reachable via the API yet. Artifacts are still sealed once at generation (manifest binds their sha256)."]
fn regeneration_is_byte_deterministic() {
    if !oxidize_pdf_corpusgen::cells::font_is_available() {
        eprintln!("SKIP: pinned font absent");
        return;
    }
    let spec = serde_json::json!({
        "page_id": "det", "width": 200.0, "height": 120.0,
        "blocks": [ { "order": 0, "kind": "title", "bbox": [10.0, 10.0, 120.0, 30.0], "text": "DETERMINISM" } ]
    });
    let source = serde_json::to_vec(&spec).unwrap();
    let cell = oxidize_pdf_corpusgen::cells::lookup("text-page").expect("text-page exists");
    let a = oxidize_pdf_corpusgen::cells::generate(cell, &source).expect("generate a");
    let b = oxidize_pdf_corpusgen::cells::generate(cell, &source).expect("generate b");
    assert_eq!(
        a, b,
        "generation must be byte-deterministic once #962 lands"
    );
}

#[test]
fn empty_pagespec_is_rejected() {
    // A page with no content is the retired image-only failure in disguise.
    let bad = br#"{"page_id":"x","width":100.0,"height":100.0,"blocks":[]}"#;
    let cell = oxidize_pdf_corpusgen::cells::lookup("text-page").expect("text-page exists");
    let err = oxidize_pdf_corpusgen::cells::generate(cell, bad).expect_err("empty is rejected");
    assert!(err.contains("no text blocks"), "unexpected error: {err}");
}

#[test]
fn manifest_roundtrips_and_verifies() {
    use oxidize_pdf_corpusgen::manifest::{hex_sha256, FileRef, Manifest, SourceRef, SCHEMA};

    let dir = std::env::temp_dir().join(format!("corpusgen-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let pdf = b"%PDF-1.4 stub for manifest test";
    std::fs::write(dir.join("document.pdf"), pdf).expect("write stub");

    let manifest = Manifest {
        schema: SCHEMA.to_string(),
        generator: "oxidize-pdf-corpusgen".into(),
        generator_version: "0.1.0".into(),
        cell: "text-page".into(),
        cell_version: "0".into(),
        created_utc: "2026-01-01T00:00:00+00:00".into(),
        pinned_pdf_date: oxidize_pdf_corpusgen::cells::PINNED_PDF_DATE.into(),
        source: SourceRef {
            sha256: hex_sha256(b"source"),
            size: 6,
        },
        outputs: vec![FileRef {
            path: "document.pdf".into(),
            size: pdf.len() as u64,
            sha256: hex_sha256(pdf),
        }],
        oracle: None,
    };
    manifest.write(&dir).expect("write manifest");

    let read = Manifest::read(&dir).expect("manifest parses and schema matches");
    assert!(
        read.verify_outputs(&dir).is_empty(),
        "sealed output must be intact"
    );

    // Tamper detection: flipping bytes breaks the recorded sha256.
    std::fs::write(dir.join("document.pdf"), b"%PDF-1.4 tampered!!!").expect("tamper");
    let problems = read.verify_outputs(&dir);
    assert_eq!(problems.len(), 1, "tampered output must be flagged once");

    std::fs::remove_dir_all(&dir).ok();
}
