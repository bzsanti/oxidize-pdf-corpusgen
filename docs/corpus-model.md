# Corpus model v1

Status: authoritative for what sealed artifacts may be claimed. Supersedes any
reading of the catalogue as "a corpus of representative PDFs" — it is not that
(yet), and this document says exactly what it is.

## The circularity problem this model exists to bound

Every v1 cell built its base PDF with the **published `oxidize-pdf` writer** —
the same library whose extraction the corpus is meant to measure. That is not a
verification loop (the extraction ground truth is the pagespec, fixed before
the PDF exists — README rule 2), but it *does* bound the corpus's style space
by what that one writer can emit:

- font embedding only via `/FontFile2` + the library's own `/Type0` +
  `/ToUnicode` dialect (no Type1/CFF, no symbolic fonts, no missing-ToUnicode
  subsets);
- one content-stream layout idiom (`text-page` even emits it uncompressed);
- one xref/object-stream family per `WriterConfig` choice.

If oxidize-pdf's writer and parser ever share a hidden assumption, round-trip
tests pass in silence. The fix adopted here has three parts: label the current
cells by what they actually prove (C1), add base families written by
independent producers (C2), and judge every sealed artifact's text layer with
an oracle from a third codebase (rule 4, now implemented).

## The claims

A benchmark result may be phrased **only** against the claim its cells carry.

| Claim | Statement | Base family | What it does NOT claim |
| --- | --- | --- | --- |
| **C1 — internal consistency** | What oxidize-pdf's writer emits, its parser reads back losslessly (extracted text/structure = pagespec). | `oxidize-pdf` | Any third-party validity. Shared-assumption bugs are invisible here by construction. |
| **C2 — producer robustness** | oxidize-pdf extracts from PDFs written by independent generators with their own embedding/layout idioms. | external producers (v1: `reportlab`) | The real-world producer tail (Word, LibreOffice, scanners, legacy tools). Each added producer widens coverage one style family at a time; the tail needs real PDFs, which is a product-side corpus, not this instrument's job. |
| **C3 — container recovery** | oxidize-pdf's `recovery` classifies each injected container malformation and applies the expected `RepairStrategy`. | mutations over **both** families | That qpdf detected anything: qpdf is a lenient structural oracle (flags `truncated`, tolerates the rest); detection is measured on oxidize-pdf's side. Mutation targets are the container only — embedded streams stay intact. |

## Cell → claim map (current catalogue)

| Cell id | Base producer | Claim(s) |
| --- | --- | --- |
| `text-page` | oxidize-pdf | C1 |
| `text-page-missing-eof`, `-truncated`, `-corrupt-xref`, `-invalid-header` | oxidize-pdf + corpusgen mutation | C3 (over a C1 base) |
| `foreign-text-page` | reportlab | C2 |
| `foreign-text-page-missing-eof`, `-truncated`, `-corrupt-xref`, `-invalid-header` | reportlab + corpusgen mutation | C3 (over a C2 base) |
| `text-page-xref-stream`, `text-page-modern`, `text-page-compressed` | oxidize-pdf (`WriterConfig` variants) | C1 (container-form axis) |

Planned axes stay evidence-gated (README rule 3): **container form now wired
on the C1 side** via `WriterConfig` — `text-page-xref-stream`,
`text-page-modern` (xref + object streams + Flate), `text-page-compressed`;
`use_object_streams` alone is invalid on the published writer (no `/Root`, see
the 2026-12-24 evidence report) so object-stream coverage rides the modern
combination. Remaining axes: tagging, security (RC4/AES), additional producers,
linearized / incremental container form.

## Toolchain (pinned by file hash, license-neutral)

The producer and the oracle run from one venv materialized by
`tools/setup.sh` against `tools/requirements.txt` (full closure). The manifest
records: producer name+version, oracle name+version, and the sha256 of the
requirements file — so a sealed run states the exact toolchain that reproduces
it. Rationale: seal reproducibility, not CI convenience.

| Tool | Role | License | Independence |
| --- | --- | --- | --- |
| `oxidize-pdf` 5.9.1 | C1 base writer | MIT | the library under test (deliberate for C1) |
| `reportlab` (BSD) | C2 foreign base writer | BSD-3 | separate codebase, own TTFont subsetter + ToUnicode emitter |
| `pdfplumber` / `pdfminer.six` (MIT) | text-layer oracle for **all** sealed cells | MIT | separate codebase from both writers |
| `qpdf` | structural oracle for **clean** bases only | Apache-2.0 | separate codebase; lenient by design on defect cells |

## Oracle contract

1. Every sealed artifact carries oracle results in its manifest. A missing
   tool makes `check` fail: skipped is never pass (rule 4).
2. **Text-layer oracle** (`tools/oracle_pdfplumber.py`): extracts text and
   rects from the sealed PDF with pdfplumber and compares, normalized
   (NFKC + whitespace), against the pagespec recorded in the manifest.
   Equations/figures are crops — no text GT expected; their presence is
   checked structurally (image XObjects at the block rects).
3. Clean bases must pass the oracle; a failing oracle on a base means the
   producer's output style broke a third-party reader, which is itself a
   corpus defect (the artifact is not sealed as valid).
4. Defect cells record the mutation applied and its expected
   `CorruptionType`/`RepairStrategy` mapping; their acceptance is scored by
   the oxidize-pdf benchmark, not by `check` — here `check` only verifies the
   mutation is deterministic and the manifest seals it.
5. The oracle validates foreign bases *before* they are ever read by
   oxidize-pdf: a PDF corpusgen did not write that still round-trips to its
   pagespec is the corpus's claim of extraction-truth, independent of the
   library under test.

## Provenance

Unchanged and load-bearing (README rule 1): corpus annotation drives content,
font bytes and third-party images stay out of git, generated PDFs are derived
data and live outside the repo. The `pagespec` remains the only content
contract cells consume; producers never read raw corpus formats.
