# oxidize-pdf-corpusgen

Generator of **synthetic, text-extractable PDFs built from document images**,
with sealed provenance. Companion to
[oxidize-pdf](https://github.com/bzsanti/oxidizePdf); a measuring instrument,
not a product component. Status: **v0.x, schema unstable**.

## Why this exists

Several document types we care about have good public test data **only as
images**, never as PDFs: receipts (ICDAR SROIE), invoices (CORD), and
document-parsing benchmarks such as **OmniDocBench v1.6**, which ships every
page as a document image plus a structured transcription/layout ground truth.

oxidize-pdf is an **extraction library, not an OCR engine**. Point it at an
image-only PDF and it correctly returns nothing, because there is no text layer
to extract — so *wrapping* the image as an image-XObject measures no extraction
behaviour at all.

The instrument therefore does the opposite: it turns the document into a real
PDF **with an extractable content layer** — text placed with embedded fonts,
typed blocks, tables, reading order — reconstructed from the ground truth the
source already fixes. It then generates **adversarial variants** of that PDF
(font and text-encoding choices, structural tagging, container form such as
xref/object streams, encryption, and injected PDF malformations), each aimed at
a specific extraction or recovery path in the parser. The question it answers:

> Given a document whose true content is already known, how much of it does
> oxidize-pdf recover as we break the container around it?

## The rules (they are the point)

1. **The code is MIT; the outputs are derivative data.** A generated PDF encodes
   the content of a real, third-party document (its transcription and layout),
   so it inherits the source corpus's terms. This repository publishes the
   generator, cell schemas and manifests — never corpora of derived PDFs. Every
   artifact directory carries a `manifest.json` provenance sidecar sealing,
   today: source bytes sha256 + size, cell + version, generator version, pinned
   logical date, and any external-oracle result. Recording *which* corpus/
   annotation produced the content (and any OCR step) is added to the schema
   with the first text-bearing cell, as a manifest version bump. Published
   results must cite the source corpus.
2. **Content is ground truth, never our own belief.** The synthetic PDF's text
   and structure are reconstructed from the corpus's independent annotation —
   or, only when a corpus supplies no transcription, from an OCR pass recorded
   as such in the manifest. The reference answer exists *before* the PDF does;
   that is what stops the benchmark from grading its own assumption.
3. **No axis without evidence.** A cell variant is implemented only when it
   stresses a *named* extraction/recovery capability of oxidize-pdf, and the
   catalogue lists **only** cells the build can actually emit. An advertised
   variant with no implementation is the failure mode retired from oxidize-pdf
   in #903/#931. (This is why the old `jpeg-image-page` image-XObject cell was
   removed: an image-only page exercises no extraction path.)
4. **External oracles judge.** `check --qpdf` runs qpdf over the output for
   structural validity (a missing tool is recorded as *skipped*, never as pass);
   extraction correctness is graded against the source annotation and a
   reference decoder/OCR — never by oxidize-pdf certifying its own fixture.
   Implemented as `check --oracle`: a pinned `pdfplumber`/`pdfminer.six`
   sidecar compares the sealed PDF's text layer against the pagespec
   (`tools/`, see `docs/corpus-model.md`); pdfium/veraPDF can join later.

Determinism: each artifact is sealed once at generation (the manifest binds its
sha256), and defect mutations are pure functions of the clean bytes (determinism
covered by unit tests). Byte-identical **regeneration across runs** of the same
cell is still blocked by
[oxidizePdf#962](https://github.com/bzsanti/oxidizePdf/issues/962) (every public
save path re-stamps `ModDate` at write time), so `tests/smoke.rs` carries the
cross-run check as `#[ignore]`d against that issue rather than dropping it.

## Using it

```sh
cargo run -- cells
cargo run -- wrap <cell-id> <input> <out-dir>/
cargo run -- check <out-dir>/ --qpdf --oracle
bash tools/setup.sh   # pinned Python toolchain: reportlab producer + pdfplumber oracle
```

The first cell, **`text-page`**, turns a normalized **pagespec** into a PDF. The
pagespec (v1) is a faithful, corpus-agnostic distillation of a real page — page
size, and per block: reading `order`, a `kind` (title/text/header/footer/caption/
figure/table/equation/…), an axis-aligned `bbox` **plus the original `poly`** (so
skewed regions survive), and the block's real content: `text`, a table `html`, or
an equation `latex`. It mirrors what **OmniDocBench v1.6** ships per block, so the
cell targets a faithful replica of the original, not a text dump.

`examples/omnidoc_pagespec.rs` produces a pagespec from the pinned OmniDocBench
GT (already materialized in the oxidize-pdf sibling repo — never re-downloaded)
and writes it **outside** the repo (derived data, rule 1). Generation embeds a
real font pinned by sha256 (`fonts/manifest.json` + `fonts/download.sh`, same
pattern as the corpora — font bytes are never committed):

```sh
bash fonts/download.sh                       # materialize pinned font(s)
cargo run --release --example omnidoc_pagespec -- \
  <OmniDocBench.json> <page_index> page.json
cargo run -- wrap text-page page.json out/page-001/
cargo run -- check out/page-001/ --qpdf
```

**Status of `text-page`:** each block is laid as *live* PDF text (text, else
`latex`, else the visible text of a table `html`), in reading order, at its box,
with a real embedded font; control characters are sanitized, logical lines are
joined into one text run per block/cell, and the font is scaled down to fit the
available width so nearby blocks and columns do not overlap in extracted text
(`src/layout.rs`, mirrored with exact TTFont metrics in
`tools/render_reportlab.py` for C2); **tables** are rebuilt as genuine PDF table
structure (a rectangular grid normalized from the GT HTML's colspan/rowspan via
the in-repo `html_table` parser) sized to their original footprint; and
**equations/figures** are reconstructed as faithful image crops of the source
page (decode → crop → PNG → image XObject at the box).
Because the font is Unicode-keyed, text is written as code points (`<4F60597D>
Tj`) inside a `/Type0 /Identity-H` face with a `/ToUnicode` CMap — genuinely
extractable. Verified against real OmniDocBench pages: a Chinese text page
(247 CJK code points, `/FontFile2`), an English page with two tables (66 in-page
rectangles, no off-page overflow) and figures (image XObjects) — all qpdf exit 0.

**`foreign-text-page` (C2)** renders the *same* pagespec through reportlab via
the pinned sidecar (`tools/render_reportlab.py`): reportlab's own TTFont
subsetter and encoding choices — for ASCII it even picks a simple
`/Subtype /TrueType` face where oxidize-pdf writes `/Type0 /Identity-H`, which
is exactly the dialect diversity the corpus needed. Its bases are additionally
byte-deterministic today (reportlab invariant mode pins date + ID; the
oxidize-pdf bases remain blocked on #962). Every clean base — from either
producer — must pass the independent pdfplumber text oracle before it is
trusted: `check --qpdf --oracle`; a requested oracle whose tool is absent fails
the check (skipped is never pass). Defect cells record oracle results without
gating: their acceptance is scored on oxidize-pdf's recovery side.

Generation inputs resolved by env (all live outside git, rule 1):

- embedded font: `CORPUSGEN_FONT`, else `fonts/files/<pinned>` (`fonts/download.sh`).
- source images for equation/figure crops: `CORPUSGEN_IMAGE_ROOT` + the block's
  `page_id`. Without it, equations fall back to their `latex` text and figures
  are skipped.

The `image` crate is a **runtime dependency** for this reason (crop/re-encode is
part of generation, not just tests). Pinned font: **Noto Sans SC** (OFL), covering
Latin + Simplified Chinese.

Still open for full fidelity (each a new versioned cell, not a mutation):

- **Other scripts** (TC/JP/KR, …): add a pinned font entry only when a real
  page needs it.
- **Per-column table widths**: the GT `html` has none → equal columns (structure
  faithful, exact column geometry approximate).

The pagespec stays the neutral contract, so CORD/SROIE feed the same cells later.

## Corpus model

`docs/corpus-model.md` is authoritative for what sealed artifacts may be
claimed: **C1** internal consistency (base written by oxidize-pdf itself),
**C2** producer robustness (foreign base written by reportlab), **C3**
container recovery (deterministic mutations over both families). Every cell
id maps to its claim; a benchmark result is only phrased against the claims
its cells carry.

## Cell model (target)

A *cell* is one recipe `(source document × content reconstruction × PDF
container / malformation) → a PDF artifact class`. Planned axes, each to be
wired only with evidence naming the parser capability it stresses:

| Axis | Values | Stresses (oxidize-pdf) |
| --- | --- | --- |
| text encoding | WinAnsi / UTF-16, standard-14 vs embedded subset, `ToUnicode` | byte→character mapping and glyph recovery |
| typography | simple font, CID/Type0, missing widths | font and width reconstruction |
| layout | flow order, absolute positioning, multi-column, reading order | element ordering (the #910-class) |
| structure | untagged, marked-content, tagged `/StructTreeRoot` | semantic element extraction |
| container | classic xref (baseline), xref stream, object streams + Flate + 1.5 (as `text-page-modern`), Flate-only — **wired**; linearized, incremental update — planned | xref / object-stream parsing |
| security | plain, RC4-40, AES-128 recipient | decryption path (coordinate after #642) |
| defect | broken xref, dangling refs, bad `/Length`, truncated stream, corrupt header/EOF | recovery branches: `RebuildXRef`, `FixStructure`, `ExtractContent`, `ReconstructFragments` |

The **defect** axis is the direct successor of the removed image cell: the
recovery surface already lives in oxidize-pdf's `recovery` module, whose
`CorruptionType` enumeration names the exact malformations to synthesize and the
`RepairStrategy` each maps to.

## Consuming it (known clients)

- **oxidizePdf#948** (enterprise benchmark): gives document types that only
  exist as images a synthetic PDF *face* with known content, so extraction can
  be scored against the annotation instead of against a hand-written guess.
- **oxidizePdf#910 / reading-order behaviour**: positioned-text cells that
  reconstruct a document's layout as real content.
- **oxidizePdf#950** (JPXDecode pages in *real* scanned PDFs) is oxidize-pdf's
  own decode concern for third-party image PDFs; this generator's synthetic PDFs
  are text-bearing by construction and sit **beside**, not inside, that problem.

## Roadmap (each axis needs its evidence case)

1. **Faithful OmniDocBench cell** (in progress): pagespec v1 +
   `examples/omnidoc_pagespec.rs` extract real blocks (text / `html` tables /
   `latex`, `poly`, `order`); interim `text-page` places them as live text in
   reading order. Remaining for "todo": embedded fonts incl. CJK, tables rebuilt
   as structure, equations/figures rendered from the image region (see blockers
   in *Using it*).
2. **First defect cells** — **done**, on **both** base families:
   `text-page-{missing-eof,truncated,corrupt-xref,invalid-header}` (C3 over C1)
   and `foreign-text-page-{…}` (C3 over C2): a faithful page with one
   deterministic *container* mutation (embedded content streams untouched),
   each mapped to an
   oxidize-pdf `CorruptionType`/`RepairStrategy`. Note honestly: **qpdf is a
   lenient structural oracle** — it flags `truncated` (exit 2) but tolerates the
   others (exit 0/3); per-defect detection is measured on oxidize-pdf's own
   `recovery` side (the benchmark), which is the point of the axis.
3. **More variants**: container form — **partially done**
   (`text-page-xref-stream`, `text-page-modern`, `text-page-compressed`, each
   flipping one WriterConfig axis; measured caveat: `use_object_streams` alone
   emits a container qpdf cannot open — see the 2026-12-24 evidence report —
   so object-stream coverage rides the `modern()` combination). Remaining:
   linearized, incremental (needs an append flow, not a flag), text encoding,
   tagged structure — each justified by the oxidize-pdf capability it stresses.
4. **CI**: build a committed synthetic pagespec, `wrap text-page`, run
   `check --qpdf`, and *assert the oracle actually ran* (a sealed `passed: true`,
   not a silent skip), so the structure-oracle path is exercised on every push.

## License

MIT (this code). Generated artifacts are derivative data of the source
documents/corpora and carry their terms — see rule 1.
