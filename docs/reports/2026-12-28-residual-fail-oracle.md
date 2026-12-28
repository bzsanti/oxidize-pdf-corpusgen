# Validation evidence — residual FAIL_ORACLE reduction (2026-12-28)

Plan: `Corpusgen: reducir los 197 FAIL_ORACLE residuales` (rev. 55+), paso
`residual-fail-oracle`. Base commit: `de3d533`, branch
`rescope/synthetic-text-pdfs`. Matrix: `text-page`, `foreign-text-page`,
`text-page-modern` × 981 OmniDocBench v1.6 GT pages = **2.943 PDFs** under
`~/datasets/corpusgen-runs/2026-12-25-gt-expansion/`.

## Diagnosis of the 197 residual failures

71 distinct pages, 197 cells. Classification by missing GT block (per blocked
cell, using pdfplumber's `extract_text` against the pagespec):

- 454 missing blocks whose text cannot fit even at the previous 2.0 pt minimum
  in its own bbox width (typical: narrow vertical CJK columns on p67, ~16 pt
  wide × 370 pt tall holding 29–56 characters; long ~2.000-char blocks on p242).
- 120 missing blocks from baseline collisions between neighbouring runs,
  including overflowing 2.0 pt runs bleeding into adjacent blocks (p148: a
  6.1 pt reference line interleaved with a 2.0 pt overflowing run 2.2 pt away).
- 69 missing blocks from overlapping GT bboxes; 12 missing table cells
  (partly IPA glyphs not in Noto Sans SC).

## Change

Lower the single-line font-size floor from **2.0 pt to 0.5 pt** in both
producers, keeping width-bounded scaling to `min(bbox_width, page_width - x0) -
4.0` and exact TTFont metrics on the C2 side:

- `src/layout.rs::fit_single_line` (C1 layout helper, unit test updated)
- `src/cells.rs::render_table` (C1 table cell floor)
- `tools/render_reportlab.py::fit_single_line` and `draw_table` (C2 floor)

No new dependencies, no hand-rolled PDF bytes, no change to the pagespec
contract or to the third-party oracle. The C1/C2/container-form cell catalogue
and the defect mutations are unchanged.

## Probes before the full re-seal

- 40 failing pages + 20 passing controls: `13 → 107 PASS` of 120 failing-page
  cells, `60/60` controls unchanged.
- All 71 failing pages + 50 passing controls: `16 → 199 PASS` of 213
  failing-page cells (197 → **14** failures), `150/150` controls unchanged.

## Results (final `seal_results.tsv`, `CORPUSGEN_FORCE=1`)

| Cell | Claim | Previous PASS | Final PASS | Final FAIL_ORACLE |
| --- | --- | ---: | ---: | ---: |
| `text-page` | C1 | 916 | 978 | 3 |
| `text-page-modern` | C1 | 916 | 978 | 3 |
| `foreign-text-page` | C2 | 914 | 973 | 8 |
| **Total** | | **2.746 (93,3%)** | **2.929 (99,5%)** | **14 (0,5%)** |

`qpdf --check: pass` on all 2.943 PDFs, 0 wrap failures. Per-page: 973 pages
pass all three cells; 3 fail all three (p67, p242, p630); 5 fail only
`foreign-text-page` (p307, p400, p442, p689, p906).

**Remaining 14 failures (structural, not parameter-tunable):**

| Pages | Cause |
| --- | --- |
| p67 (3 cells) | Traditional vertical CJK columns (23 missing blocks); horizontal single-line runs cannot represent vertical column reading order. |
| p242 (3 cells) | Two ~2.000-char blocks in ~450 pt columns; even at 0.5 pt the single line exceeds the column. |
| p630 (3 cells) | Overlapping GT bboxes (two text blocks at the same vertical band). |
| p307, p400 (C2 only) | IPA table cells (`/ˈstʌnɪŋ/`, `[ˈtaʊə(r)]`) absent from Noto Sans SC; C1 encodes them differently and passes. |
| p442, p689, p906 (C2 only) | Residual near-baseline collisions in the reportlab dialect. |

**Honesty note (docs/corpus-model.md, README rule 4):** the 14 cells marked
`FAIL_ORACLE` carry a generated PDF and a manifest recording the third-party
verdict, but are **not** valid clean bases for C1/C2 scoring. Fixing p67 would
require a vertical-text layout strategy (a layout axis change, not authorized
here); p307/p400 would require a font with IPA coverage (new dependency).

## Static validation

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` → clean.
- `cargo test` → lib 13 passed; smoke 19 passed, 1 ignored (#962).

## Reproduce

```sh
CORPUSGEN_FORCE=1 ./scripts/seal_full_gt.sh
python3 scripts/summarize_seal.py \
  ~/datasets/corpusgen-runs/2026-12-25-gt-expansion/seal_results.tsv
```

## C3 defect-axis alignment

`CORPUSGEN_FORCE=1 ./scripts/seal_defects.sh` re-sealed all 7.848 C3 artifacts
over the updated C1/C2 bases: 7.848/7.848 `OK`, 0 wrap/check failures, and
pdfplumber pass/fail counts on the three non-truncating mutations now match the
new clean bases exactly (978/3 for C1, 973/8 for C2). See
`docs/reports/2026-12-28-full-gt-defect-axis.md` and `defect_results.tsv`.

## Not covered

- No commit, push, or PR merge performed for this step.
