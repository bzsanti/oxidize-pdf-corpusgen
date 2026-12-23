//! Invariants of the current (pre-cell) state.
//!
//! The catalogue is deliberately empty: oxidize-pdf is an extraction library,
//! not an OCR engine, so an image-only page exercises no extraction path and the
//! old `jpeg-image-page` cell was retired. These tests guard the rule that the
//! build advertises nothing it cannot do (#903/#931) and that the sealed run
//! manifest — the audit unit — still round-trips.
//!
//! When the first text-bearing cell lands, add here:
//!   * its wrap + structure assertions,
//!   * a `#[ignore]`d byte-regeneration check cross-referenced to
//!     oxidizePdf#962 (public save paths re-stamp `ModDate`, so cross-run
//!     determinism is not yet reachable through the public API).

#[test]
fn catalogue_advertises_only_implemented_cells() {
    // Empty today; must never contain a cell that cannot actually be built.
    // A new entry is only valid together with a working `generate` branch.
    for cell in oxidize_pdf_corpusgen::cells::CELLS {
        assert!(!cell.id.is_empty(), "every listed cell needs an id");
        assert!(
            !cell.justification.is_empty(),
            "cell {} must state the extraction/recovery capability it stresses",
            cell.id
        );
    }
    assert!(
        oxidize_pdf_corpusgen::cells::lookup("jpeg-image-page").is_none(),
        "the retired image-only cell must not be re-advertised"
    );
}

#[test]
fn unimplemented_cell_reports_honestly() {
    let cell = oxidize_pdf_corpusgen::cells::Cell {
        id: "placeholder",
        version: "0",
        accepts: &["annotation"],
        justification: "temporary: exercises the honest not-implemented path",
    };
    let err = oxidize_pdf_corpusgen::cells::generate(&cell, b"source")
        .expect_err("no text-bearing cell is implemented yet");
    assert!(err.contains("not implemented"), "unexpected error: {err}");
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
        cell: "text-image-page".into(),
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

    // Tamper detection: flipping a byte breaks the recorded sha256.
    std::fs::write(dir.join("document.pdf"), b"%PDF-1.4 tampered!!!").expect("tamper");
    let problems = read.verify_outputs(&dir);
    assert_eq!(problems.len(), 1, "tampered output must be flagged once");

    std::fs::remove_dir_all(&dir).ok();
}
