# Validation evidence — full OmniDocBench v1.6 GT seal (2026-12-25)

Plan: `Corpusgen: sellar las 981 páginas de OmniDocBench v1.6` (rev. 35+),
paso `full-gt-seal`. Base: `acf0854`, rama `rescope/synthetic-text-pdfs`.
Matriz elegida por el usuario: `text-page`, `foreign-text-page`,
`text-page-modern` × 981 páginas = **2.943 PDFs**.

## Environment

- Rust toolchain stable; `oxidize-pdf = "5.9"` (5.9.1), published crate.
- qpdf 11.9.0; pdfplumber 0.11.11 / pdfminer.six 20260107.
- Pinned sidecar closure `tools/requirements.txt` sha256
  `28f2f6d9ac87a2b842bcfdab19aee0b1486e9636322ca29eedc1c7797677d0dc`
  (reportlab 5.2.0 BSD; pdfplumber/pdfminer.six MIT) — unchanged.
- Pinned font Noto Sans SC (OFL), file sha256 `a3041811…9af0da` — unchanged.
- GT: 981 pages from the already materialized OmniDocBench v1.6 annotation;
  all 981 source images present in `~/datasets/omnidocbench-v1.6-aa1ee96/images`.

## Durable corpus root

`~/datasets/corpusgen-runs/2026-12-25-gt-expansion/` (outside git by README
rule 1): `p0/`…`p980/` each with `pagespec.json` and three sealed cells
(`manifest.json` + `document.pdf`), plus `previews/`, `regression/`, and
`seal_results.tsv` (last status per `(page, cell)` with sha256 prefix and oracle
detail). Size: ~1.3 GB. No corpus output or pagespec is in git.

Reproduce: `./scripts/seal_full_gt.sh` (resumable: keeps cells whose manifest
passes `check --qpdf --oracle`); aggregate with
`python3 scripts/summarize_seal.py <root>/seal_results.tsv`.

## Results (2.943/2.943 PDFs generated, 0 wrap failures)

| Cell | Claim | PASS | FAIL_ORACLE | FAIL_WRAP |
| --- | --- | ---: | ---: | ---: |
| `text-page` | C1 | 677 | 304 | 0 |
| `text-page-modern` | C1 | 677 | 304 | 0 |
| `foreign-text-page` | C2 | 528 | 453 | 0 |
| **Total** | | **1.882 (63.9%)** | **1.061 (36.1%)** | **0** |

Per-page pattern: 527 pages pass all three cells; 303 pages fail all three;
150 pages fail only `foreign-text-page` (C1 passes both); 1 page fails only the
two C1 cells. First failure type by oracle check: `text` 746, `cell` 201,
`footer` 38, `caption` 36, `reference` 20, other 10.

**Honesty note on gating (docs/corpus-model.md, README rule 4):** clean bases
must pass qpdf AND pdfplumber to be sealed as valid. Cells marked
`FAIL_ORACLE` have a generated PDF and a manifest recording the oracle verdict,
but are **not** valid clean bases for C1/C2 scoring. qpdf passed on all 2.943
PDFs. The dominant failure mode is approximate layout: long GT text is drawn
without line wrapping inside its bbox, so adjacent blocks/columns overlap in
extracted text; on 303/981 pages it affects both producers identically, and on
150/981 pages only the C2 sidecar. Fixing layout fidelity (wrapping to box
width) is a separate design decision, not taken here.

## Fixes found by the full-GT sweep

1. **Ragged table rows (86 pages, 172 C1 cells):** `src/cells.rs::render_table`
   passed OmniDocBench rows with `colspan` sum below table width straight to
   `oxidize_pdf::text::Table::add_custom_row`, which rejected them with
   `Total colspan doesn't match column count`. Normalized to a rectangular grid
   using the same occupancy rule as `tools/render_reportlab.py::table_grid`.
   Regression test: `ragged_table_rows_are_normalized_for_the_writer`.
2. **Sidecar stderr warnings (p506/`foreign-text-page`):** PIL's
   `DecompressionBombWarning` on a large GT image was written before the
   single-line JSON meta, breaking `serde_json::from_slice(&out.stderr)`.
   `src/cells.rs::build_reportlab_page` now parses the last non-empty stderr
   line.

## Static validation

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` → clean.
- `cargo test` → lib 11 passed; smoke 16 passed, 1 ignored (#962).

## Not covered / still open

- Layout fidelity (wrapping text to bbox/column width) is unchanged; 1.061
  oracle verdicts record its impact.
- Defect axis was not multiplied over the 981 pages (exercised on p0/p138 over
  both base families in the 2026-12-24 evidence).
- C1 cross-run byte determinism remains blocked on oxidizePdf#962.
- No commit, push, or PR merge performed in this session.
