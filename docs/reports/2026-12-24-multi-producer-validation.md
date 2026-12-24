# Validation evidence — multi-producer corpus + independent oracle (2026-12-24)

Plan: `Corpusgen: corpus multi-productor con oráculo independiente` (rev. 10).
Branch `rescope/synthetic-text-pdfs`, base commit `1afd911`.

## Environment

- Rust toolchain stable (`cargo test` below), `oxidize-pdf` published 5.9.1.
- qpdf 11.9.0 (structural oracle). Python 3.12.3.
- Pinned sidecar toolchain: `tools/requirements.txt` sha256
  `28f2f6d9ac87a2b842bcfdab19aee0b1486e9636322ca29eedc1c7797677d0dc`
  → reportlab 5.2.0 (BSD), pdfplumber 0.11.11 / pdfminer.six 20260107 (MIT).
- Pinned font: Noto Sans SC (OFL), `fonts/manifest.json` sha256
  `a3041811…9af0da` (unchanged from 2026-12-23 handoff).

## Static validation

- `cargo fmt --check` → clean.
- `cargo clippy --all-targets -- -D warnings` → clean.
- `cargo test` → lib 11 passed; smoke 14 passed; 1 ignored
  (`regeneration_is_byte_deterministic`, still blocked on oxidizePdf#962 — the
  foreign family determinism is covered instead by
  `foreign_base_is_byte_deterministic`, passing).

## End-to-end on real OmniDocBench v1.6 data

Persistent corpus root (outside git by README rule 1; durable per the global
artifact rule): `~/datasets/corpusgen-runs/2026-12-24-multi-producer/`, with
`p0/` and `p138/` each holding `pagespec.json` + one sealed directory per cell.
The first pass of this validation wrote its outputs to a transient temp dir,
which violates the global artifact rule (no ephemeral working zones); the whole
matrix was re-sealed under the persistent root and this table reflects that
run. Manifests record `source.path` inside the root, so every seal is
re-readable by `check --oracle` indefinitely.

Inputs (never copied into git; manifests record path + sha256):

- page 0 — `eastmoney_…jpg_11.jpg`, `simplified_chinese`, 10 blocks (CJK, title,
  figures) — pagespec sha256 `71cbf44769135dd8…`
- page 138 — `docstructbench_…_ceat.200600410.pdf_5.jpg`, english, 17 blocks
  (2 tables, figures, captions) — pagespec sha256 `d7a2b834b08c3560…`

Commands per cell: `wrap <cell> <pagespec> <dir>` then
`check <dir> --qpdf --oracle`. Artifact sha256 prefixes:

| Cell | Base producer | qpdf | pdfplumber oracle | document.pdf |
| --- | --- | --- | --- | --- |
| p0/text-page | oxidize-pdf 5.9.1 | pass 0 | pass (10 blocks) | `a518ee090f5c1608` |
| p0/foreign-text-page | reportlab 5.2.0 | pass 0 | pass (10 blocks) | `206e9f7ac717cbc1` |
| p138/text-page | oxidize-pdf 5.9.1 | pass 0 | pass (17 blocks) | `b8e87541e343e2fd` |
| p138/foreign-text-page | reportlab 5.2.0 | pass 0 | pass (17 blocks) | `5dafcf0384582064` |
| p0/text-page-missing-eof | oxidize-pdf | pass 0 | pass — recorded | `632b056d772c405c` |
| p0/text-page-truncated | oxidize-pdf | FAIL 2 — recorded | unparseable — recorded | `d83de26db61fcd39` |
| p0/text-page-corrupt-xref | oxidize-pdf | pass 3 | pass — recorded | `189786e30c691abd` |
| p0/text-page-invalid-header | oxidize-pdf | pass 3 | pass — recorded | `869d18793a0ef8ce` |
| p0/foreign-text-page-missing-eof | reportlab | pass 0 | pass — recorded | `dbaf06ef2b080058` |
| p0/foreign-text-page-truncated | reportlab | FAIL 2 — recorded | unparseable — recorded | `609e6a8a7d428c0c` |
| p0/foreign-text-page-corrupt-xref | reportlab | pass 3 | pass — recorded | `86027db564b64c46` |
| p0/foreign-text-page-invalid-header | reportlab | pass 3 | pass — recorded | `f72bad56015818b2` |
| p138/foreign-text-page-truncated | reportlab | FAIL 2 — recorded | unparseable — recorded | `de095929ff9471ba` |

Gating (as implemented and documented): clean bases must pass every requested
oracle; defect cells (manifest `mutation` set) record oracle results and exit 0 —
acceptance is scored on oxidize-pdf's `recovery` side (benchmark, product
repo). A requested oracle whose tool is absent makes `check` FAIL.

## Findings

1. **Producer dialects verifiably differ.** On the CJK page, oxidize-pdf writes
   `/Type0` + `/Identity-H` + `/CIDFontType2`; reportlab writes a simple
   `/Subtype /TrueType` face (byte encoding + `/ToUnicode` + `/FontFile2`) plus
   a base-14 `/Type1` reference. The C2 family therefore exercises extraction
   paths the C1 round-trip never touches.
2. **The foreign family is byte-deterministic TODAY** (reportlab invariant mode
   pins the document timestamp to `D:20000101000000+00'00'` and the file ID;
   sealed by `foreign_base_is_byte_deterministic`). Observed same-day across
   the two sealing passes: every foreign artifact hash is unchanged
   (`206e9f7a…`, `5dafcf03…`, `dbaf06ef…`, …), while the oxidize-pdf bases all
   changed (`a6cb8028…` → `a518ee09…` on p0) — cross-run determinism remains
   blocked only for C1 bases by oxidizePdf#962.
3. **pdfplumber is lenient on container defects, like qpdf.** It opens
   `invalid-header` files (it does not check the magic), survives
   `missing-eof`/`corrupt-xref`, and only fails to parse `truncated` (no
   `/Root`). This confirms the oracle's role: extraction truth on clean bases;
   defect acceptance must be (and is) graded on oxidize-pdf's recovery side.
4. **Oracle caught a real corpusgen bug during validation**: the first
   tag-stripping implementation merged adjacent `<td>` texts into phantom
   tokens (`flow` + `11 Lift` → `flow11Lift`) and reported 3 false table-cell
   failures on p138. Fixed by treating tag boundaries as separators
   (`tools/oracle_pdfplumber.py`, `tools/render_reportlab.py`); rerun passed.

## Container-form axis (added after the first evidence pass)

Three C1 cells flip one `WriterConfig` field over the faithful oxidize-pdf
page. e2e on p0/p138 with both oracles; artifact sha256 prefixes:

| Cell | Flag(s) | Structure (byte-level) | qpdf | pdfplumber oracle | document.pdf (p0 / p138) |
| --- | --- | --- | --- | --- | --- |
| text-page-xref-stream | `use_xref_streams` | `/Type /XRef` | pass 0 | pass | `7a00766a67f78fd7` / `fafe04dbcf3c4fca` |
| text-page-modern | xref+objstms+`compress_streams`, 1.5 | `/Type /XRef` + `/Type /ObjStm` | pass 0 | pass | `978dd340dc4f0720` / `8c588b4dc376131e` |
| text-page-compressed | `compress_streams` | `/FlateDecode` count > baseline; plaintext hex gone | pass 0 | pass | `5cd360fae722c451` / `27bf71c3045a2f15` |

Unit tests (`container_form_variants_emit_their_structure`,
`independent_oracle_passes_on_container_variants`) carry the byte-level and
oracle assertions; the classic baseline is the negative control (no `/Type
/XRef`, no `/ObjStm`, 2 baseline `/FlateDecode` from font/image only).

**Writer bug found by the independent oracle**: `use_object_streams` **alone**
(classic xref table) emits a PDF that even qpdf rejects — `unable to find
/Root dictionary`, exit 2. This is the circularity failure mode
`docs/corpus-model.md` exists to catch: a round-trip against oxidize-pdf's own
parser had no reason to surface it. Object-stream coverage therefore rides the
`modern()` combination (`text-page-modern`), never the single flag. Candidate
for an oxidize-pdf issue report (not filed — needs authorization).

## Not covered / still open

- C1 cross-run byte determinism: still `#[ignore]`d, blocked on #962.
- Table column widths: equal-width approximation (unchanged).
- Scripts beyond Latin + Simplified Chinese need new pinned font entries.
- Only reportlab is a C2 producer; further producers (and the real-PDF tail)
  remain outside this instrument by design (docs/corpus-model.md).
- `.github/workflows/ci.yml` untouched; whether corpusgen gets a CI job is an
  open maintainer decision, not a technical constraint of the seal.
- Not pushed, not merged: PR #1 stays unmerged pending authorization.
