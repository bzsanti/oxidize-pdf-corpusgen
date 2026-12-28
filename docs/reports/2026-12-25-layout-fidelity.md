# Validation evidence — layout fidelity and full re-seal (2026-12-25)

Plan: `Corpusgen: fidelidad de layout y re-sellado completo` (rev. 40), paso
`layout-fidelity`. Base: `acf0854`, rama `rescope/synthetic-text-pdfs`.
Matrix: `text-page`, `foreign-text-page`, `text-page-modern` × 981 OmniDocBench
v1.6 GT pages = **2.943 PDFs**, re-sealed with `CORPUSGEN_FORCE=1` under
`~/datasets/corpusgen-runs/2026-12-25-gt-expansion/`.

## Environment (unchanged from the full-GT seal)

- Rust stable; `oxidize-pdf = "5.9"` (5.9.1), published crate.
- qpdf 11.9.0; pdfplumber 0.11.11 / pdfminer.six 20260107; reportlab 5.2.0.
- Pinned sidecar closure `tools/requirements.txt` sha256
  `28f2f6d9ac87a2b842bcfdab19aee0b1486e9636322ca29eedc1c7797677d0dc`.
- Pinned font Noto Sans SC (OFL), sha256
  `a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da`.

## Changes

1. **Single text run per block/table cell with width-bounded font scaling**
   (`src/layout.rs`, `src/cells.rs`, `tools/render_reportlab.py`). GT control
   characters (`\t`, `\r`, NUL) are sanitized and logical newlines are joined
   with one space; `fit_single_line` shrinks the font (min 2.0 pt) until the run
   fits `min(bbox_width, page_width - x0) - 4.0`, so neither the page edge nor
   an adjacent column is crossed. The C2 sidecar applies the same rule with
   exact `TTFont` metrics. Table cells use one shared font size fitted to the
   equal-width column. Both families stay in the same reading order.
2. **Rectangular table normalization** (`src/cells.rs::render_table`): ragged
   OmniDocBench rows (86 pages / 172 C1 cells) are padded by the same occupancy
   rule as `tools/render_reportlab.py::table_grid` before
   `Table::add_custom_row`.
3. **Sidecar stderr parsing** (`src/cells.rs::build_reportlab_page`): takes the
   last non-empty stderr line so PIL warnings (p506) do not break JSON meta.
4. **Oracle HTML entity decoding** (`tools/oracle_pdfplumber.py::strip_html`):
   `html.unescape` on GT table cell text, matching what both producers render;
   removes false negatives on `&gt;`, `&amp;`, `&#x27;` (32 cells).

Rejected design (evidence in `src/layout.rs`): stacking wrapped lines inside
narrow/overlapping GT boxes interleave neighbouring blocks in third-party
extractors (16 regressions vs 4 fixes on a 120-page + 40-page probe).

## Probes before the full re-seal

- 20-page forced probe (`FIRST=0 LAST=19`): 60/60 PASS.
- 40 previously failing pages + 20 passing controls, column-width scaling vs
  page-edge scaling: on the 40 failing pages (120 cells) PASS went **17 → 105**
  (FAIL 103 → 15); controls stayed **60/60 PASS**.
- Cause verified by reading pdfplumber output on p122/p133/p141: two runs at
  the same baseline extended past their bbox width and interleaved characters
  in `extract_text` (e.g. `...在中国20印刷。`), even though all characters were
  present in `page.chars`.

## Results (final state of `seal_results.tsv`)

| Cell | Claim | Baseline PASS | Baseline FAIL_ORACLE | Final PASS | Final FAIL_ORACLE |
| --- | --- | ---: | ---: | ---: | ---: |
| `text-page` | C1 | 677 | 304 | 916 | 65 |
| `text-page-modern` | C1 | 677 | 304 | 916 | 65 |
| `foreign-text-page` | C2 | 528 | 453 | 914 | 67 |
| **Total** | | **1.882 (63.9%)** | **1.061 (36.1%)** | **2.746 (93.3%)** | **197 (6.7%)** |

FAIL_ORACLE reduced by **864 (-81.4%)**, with **0 wrap failures** and
**qpdf --check: pass on all 2.943 PDFs**. Per-page distribution: 910 pages
pass all three cells; 61 fail all three; 6 fail only `foreign-text-page`; 4 fail
only the two C1 cells. First failing check kind: `text` 185, `cell` 11,
`footnote` 1.

**Honesty note (docs/corpus-model.md, README rule 4):** cells marked
`FAIL_ORACLE` have a generated PDF and a manifest recording the third-party
verdict, but are **not** valid clean bases for C1/C2 scoring. The remaining 197
are mostly GT boxes whose long text still exceeds the minimum 2.0 pt single-run
fit (e.g. p67, 30 failed text blocks) or residual multi-block collisions;
fixing those needs a different layout strategy, not another parameter tweak.

## Static validation

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` → clean.
- `cargo test` → lib 13 passed; smoke 19 passed, 1 ignored (#962). New
  regressions: `long_block_is_scaled_to_fit_its_available_width`,
  `adjacent_columns_do_not_interleave`,
  `oracle_decodes_html_entities_in_table_cells`,
  `ragged_table_rows_are_normalized_for_the_writer`,
  `foreign_multiline_block_passes_independent_oracle`.

## Reproduce

```sh
CORPUSGEN_FORCE=1 ./scripts/seal_full_gt.sh
python3 scripts/summarize_seal.py \
  ~/datasets/corpusgen-runs/2026-12-25-gt-expansion/seal_results.tsv
# Oracle-only refresh (no PDF regeneration):
CORPUSGEN_FORCE=1 CORPUSGEN_CHECK_ONLY=1 ./scripts/seal_full_gt.sh
```

## Not covered / still open

- 197 FAIL_ORACLE verdicts remain on the full GT sweep (see honesty note).
- Defect axis was not multiplied over the 981 pages (exercised on p0/p138 over
  both base families in the 2026-12-24 evidence).
- C1 cross-run byte determinism remains blocked on oxidizePdf#962.
- No commit, push, or PR merge performed in this session.
