# Validation evidence — C3 defect axis over the full OmniDocBench v1.6 GT (2026-12-28)

Plan: `Corpusgen: reducir los 197 FAIL_ORACLE residuales` (rev. 55+).
Follow-up authorised by the user: multiply the defect axis after the
layout-fidelity re-seal, then re-seal C3 after the 0.5 pt floor change.
Base commit: `de3d533`, branch `rescope/synthetic-text-pdfs`.

## Matrix

The implemented catalogue (`src/cells.rs::CELLS`, `BASE_IDS`) defines **8 defect
cells**: 4 deterministic container mutations × 2 clean base families
(`text-page` / C1 and `foreign-text-page` / C2). `text-page-modern` has no
defect variants in the catalogue (no new cell definitions added here).
981 GT pages × 8 cells = **7.848 PDFs**, written beside the clean cells under
`~/datasets/corpusgen-runs/2026-12-25-gt-expansion/p0/`…`p980/`
(derived data, README rule 1). Reproduce with `./scripts/seal_defects.sh`
(resumable; `CORPUSGEN_FORCE=1` re-wraps).

## Honesty note on gating (docs/corpus-model.md, README rule 4)

Defect cells intentionally carry broken containers. `check --qpdf --oracle`
records what both oracles saw on the sealed bytes but **does not gate** C3
artifacts: acceptance is scored on oxidize-pdf's `recovery` side
(`CorruptionType` / `RepairStrategy`). Here `OK` means `wrap` produced the
artifact, the manifest seals `document.pdf` (sha256 intact), and both oracle
verdicts were recorded. qpdf is lenient by design on three of the four
mutations.

## Results (`defect_results.tsv`, last status per `(page, cell)`)

| Cell | Claim | OK / 981 | qpdf exit | pdfplumber oracle |
| --- | --- | ---: | --- | --- |
| `text-page-missing-eof` | C3 (over C1) | 981 | 0 (981) | pass 978, fail 3 |
| `text-page-truncated` | C3 (over C1) | 981 | 2 (981) | fail 981 (unparseable by design) |
| `text-page-corrupt-xref` | C3 (over C1) | 981 | 3 (981) | pass 978, fail 3 |
| `text-page-invalid-header` | C3 (over C1) | 981 | 3 (981) | pass 978, fail 3 |
| `foreign-text-page-missing-eof` | C3 (over C2) | 981 | 0 (981) | pass 973, fail 8 |
| `foreign-text-page-truncated` | C3 (over C2) | 981 | 2 (981) | fail 981 (unparseable by design) |
| `foreign-text-page-corrupt-xref` | C3 (over C2) | 981 | 3 (981) | pass 973, fail 8 |
| `foreign-text-page-invalid-header` | C3 (over C2) | 981 | 3 (981) | pass 973, fail 8 |
| **Total** | | **7.848 / 7.848** | | |

- **0 FAIL_WRAP, 0 FAIL_CHECK, 0 FAIL_SPEC.**
- qpdf outcomes are deterministic per mutation across all 981 pages: exit 0
  for `missing-eof`, 2 for `truncated`, 3 (warnings, structurally valid) for
  `corrupt-xref` and `invalid-header` — on both producer families.
- For the three non-truncating mutations, the pdfplumber pass/fail counts
  match their clean parent exactly (978/3 for C1, 973/8 for C2 after the
  0.5 pt floor re-seal), i.e. the container mutation did not change
  third-party text extraction; the 3/8 failures are the clean-base residuals
  recorded in `docs/reports/2026-12-28-residual-fail-oracle.md`.
- `truncated` is unparseable by pdfplumber on all 981 pages (`No /Root
  object!`), consistent with the 2026-12-24 evidence.

## Static validation

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` → clean.
- `cargo test` → lib 13 passed; smoke 19 passed, 1 ignored (#962).
- New versioned tooling: `scripts/seal_defects.sh`,
  `scripts/summarize_defects.py` (no new dependencies).

## Not covered

- oxidize-pdf's `recovery` scoring over these 7.848 PDFs belongs to the
  benchmark side, not to corpusgen.
- No defect variants of `text-page-modern` (not in the implemented catalogue).
- No commit, push, or PR merge performed for this follow-up.
