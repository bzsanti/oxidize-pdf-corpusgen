# Validation evidence — GT page expansion + reportlab multi-line fix (2026-12-25)

Plan: `Corpusgen: higiene de test y ampliación de páginas GT` (rev. 29+), pasos
`test-tmp-cleanup` y `more-gt-pages`. Base: `acf0854`, rama
`rescope/synthetic-text-pdfs`. Cambios locales de esta sesión (sin commit):
`tests/smoke.rs`, `tools/render_reportlab.py`, este reporte.

## Environment

- Rust toolchain stable; `oxidize-pdf = "5.9"` (resuelve 5.9.1), published crate.
- qpdf 11.9.0 (structural oracle); pdfplumber 0.11.11 / pdfminer.six 20260107
  (text-layer oracle).
- Pinned sidecar closure: `tools/requirements.txt` sha256
  `28f2f6d9ac87a2b842bcfdab19aee0b1486e9636322ca29eedc1c7797677d0dc`
  (reportlab 5.2.0 BSD; pdfplumber/pdfminer.six MIT) — unchanged.
- Pinned font: Noto Sans SC (OFL), file sha256 `a3041811…9af0da`
  (from `fonts/manifest.json`) — unchanged; covers Latin + Simplified Chinese.

## Durable corpus root

`~/datasets/corpusgen-runs/2026-12-25-gt-expansion/` (outside git by README
rule 1). `p237/`, `p304/`, `p732/`, `p825/` each hold `pagespec.json` plus three
sealed cells; `regression/` holds the p0/p138 no-regression re-wrap;
`previews/p732-foreign-text-page.png` is a 60-dpi render of the fixed cell.
Inputs
(OmniDocBench v1.6 GT + images) are the already materialized paths from the
2026-12-24 handoff, never re-downloaded and never copied into git.

## Sample (4 additional pages, 2 → 6 pages total)

| Page | data_source | language | layout | blocks | pagespec sha256 |
| --- | --- | --- | --- | ---: | --- |
| p237 | academic_literature | english | single_column | 9 (2 tables, figure) | `04a295e5882548de` |
| p304 | exam_paper | en_ch_mixed | single_column | 16 (1 table) | `8e5292580611a304` |
| p732 | newspaper | english | three_column | 18 | `bb772ca3f87d734b` |
| p825 | research_report | simplified_chinese | single_column | 18 (2 tables, footnotes) | `3b4b75ffee85c9e1` |

Selected for coverage not present in p0/p138: mixed-script page, three-column
newspaper, research report with footnotes, and a second academic table page.

## Sealed cells (`wrap <cell> <pagespec> <dir>` then `check <dir> --qpdf --oracle`)

All 12 clean cells pass qpdf (exit 0) and the pdfplumber text oracle. Artifact
sha256 prefixes (`document.pdf`):

| Page | Cell | Claim | qpdf | oracle | document.pdf |
| --- | --- | --- | --- | --- | --- |
| p237 | `text-page` | C1 | pass 0 | pass (9 blocks) | `608f53a9ac4265be` |
| p237 | `foreign-text-page` | C2 | pass 0 | pass (9 blocks) | `7b556ae2d8f3570f` |
| p237 | `text-page-modern` | C1 | pass 0 | pass (9 blocks) | `3632b91ba43173a9` |
| p304 | `text-page` | C1 | pass 0 | pass (16 blocks) | `aad1270cb79bacd5` |
| p304 | `foreign-text-page` | C2 | pass 0 | pass (16 blocks) | `f7d822c9a02547fc` |
| p304 | `text-page-modern` | C1 | pass 0 | pass (16 blocks) | `1e4479e9ba0f19b9` |
| p732 | `text-page` | C1 | pass 0 | pass (18 blocks) | `3174ff9e4bab8938` |
| p732 | `foreign-text-page` | C2 | pass 0 | pass (18 blocks) | `68e39c486b254af7` |
| p732 | `text-page-modern` | C1 | pass 0 | pass (18 blocks) | `a12350b7919e49a5` |
| p825 | `text-page` | C1 | pass 0 | pass (18 blocks) | `8d7239ce9b1bdfdf` |
| p825 | `foreign-text-page` | C2 | pass 0 | pass (18 blocks) | `1018081550e5dde8` |
| p825 | `text-page-modern` | C1 | pass 0 | pass (18 blocks) | `23d65d233d23167f` |

## Finding and fix: reportlab multi-line blocks

First pass on p732/`foreign-text-page` failed the independent oracle with
`text:·Remove or substantially minimize threat`. Root cause: `tools/render_reportlab.py`
passed a GT block containing embedded `\n` straight into `canvas.drawString`;
reportlab wrote the newline as a literal byte in the `Tj` string, and pdfminer
recovered it as `\x00` between lines, breaking the normalized substring match.
`text-page` and `text-page-modern` on the same pagespec passed — the failure was
specific to the C2 producer sidecar.

Fix in `tools/render_reportlab.py`: new `draw_lines()` helper renders each line
as its own `drawString` at successive baselines; table cells collapse internal
whitespace. Regression test added in `tests/smoke.rs`:
`foreign_multiline_block_passes_independent_oracle`. Re-wrap of
p732/`foreign-text-page` passes both oracles (`68e39c486b254af7`).

No regression on prior evidence: re-wrapping p0/`foreign-text-page`
(`206e9f7ac717cbc1`) and p138/`foreign-text-page` (`5dafcf0384582064`) with the
fixed sidecar produced byte-identical PDFs and both oracles passed. C1
(`oxidize-pdf`) bases continue to change across runs by #962 (ModDate stamped by
the published writer); manifests bind each seal by sha256.

## Static validation

- `cargo fmt --check` → clean.
- `cargo clippy --all-targets -- -D warnings` → clean.
- `cargo test` → lib 11 passed; smoke 15 passed, 1 ignored
  (`regeneration_is_byte_deterministic`, #962).
- `test-tmp-cleanup`: `TempDirGuard` in `tests/smoke.rs` cleans the three
  fixture dirs on every exit path, with a unique per-invocation name (PID +
  atomic counter) so parallel tests in one process cannot delete each other's
  fixtures. Verified no `/tmp/corpusgen-*` residue after `cargo test`.

## Not covered / still open

- Visual fidelity is approximate: on the dense three-column newspaper page
  (p732) the fixed multi-line block overlaps a nearby block in the PNG preview
  because line leading is derived from clamped font size, not GT line boxes.
  The instrument grades text-layer/structure truth via oracles, not rendering.
- Defect axis was not multiplied over the 4 new pages (already exercised on
  p0/p138 over both base families).
- 975 of the 981 GT pages remain unconsumed.
- C1 cross-run byte determinism remains `#[ignore]`d (#962).
- No commit, push, or PR merge performed in this session.
