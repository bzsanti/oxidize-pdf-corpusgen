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
   When the grid grows, pdfium/veraPDF join as independent validators.

Determinism: generation pins the logical creation date, so all non-clock bytes
are stable. Byte-identical **regeneration across runs** is blocked by
[oxidizePdf#962](https://github.com/bzsanti/oxidizePdf/issues/962) (every public
save path re-stamps `ModDate` at write time). Until a text-bearing cell exists
there is nothing to regenerate; when it lands, artifacts are sealed once at
generation time (the manifest binds their sha256) and the cross-run check is
added to `tests/smoke.rs` as `#[ignore]`d against that issue rather than quietly
dropped.

## Using it

```sh
cargo run -- cells
cargo run -- wrap <cell-id> <input> <out-dir>/
cargo run -- check <out-dir>/ --qpdf
```

The first cell, **`text-page`**, turns a normalized **page spec** — a document's
known text blocks with image-coordinate bounding boxes — into a PDF with a real,
uncompressed text layer (standard font, positioned text operators). The pagespec
is the license-neutral contract: a thin dev-side extractor produces it from a
corpus annotation (SROIE/CORD/OmniDocBench), and the cell never sees third-party
image bytes, so provenance stays explicit and the generator stays free of corpus
codecs.

```sh
cat > page.json <<'JSON'
{"width":300,"height":400,"blocks":[
  {"text":"ACME CAFE","bbox":[20,20,160,40],"category":"title"},
  {"text":"Total 12.50","bbox":[20,360,180,378]}]}
JSON
cargo run -- wrap text-page page.json out/invoice-001/
cargo run -- check out/invoice-001/ --qpdf
```

`wrap text-page` is wired; what is **not yet** wired is the SROIE-parquet →
pagespec extractor, which needs a parquet reader dependency (an open decision,
see roadmap). Until that lands, pagespecs are authored or produced out-of-band.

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
| container | classic xref, xref stream, object streams, linearized, incremental update | xref / object-stream parsing |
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

1. **Content-reconstruction cell** — **done** (`text-page` v0): a normalized
   pagespec → a clean, uncompressed text-bearing PDF, sealed manifest, qpdf
   oracle verified in tests and CLI.
2. **SROIE → pagespec extractor** — the feedstock step. Needs a **parquet reader
   dependency** (decision pending; SROIE ships only parquet, ~0.5 GB). Emits
   pagespec JSON outside the repo (derived data, never committed); the cell then
   wraps real receipt content.
3. **First defect cell** (`RebuildXRef` / `ExtractContent` targets): degrade a
   known-good text-page and assert the container malformation is what the parser
   must recover from — only once step 1/2 can prove a known text extraction.
4. **CI**: generate a repo-owned synthetic **pagespec** (a committed Rust
   example, no third-party bytes), `wrap text-page`, run `check --qpdf`, and
   *assert the oracle actually ran* (a sealed `passed: true`, not a silent
   skip), so the structure-oracle path is exercised on every push.

## License

MIT (this code). Generated artifacts are derivative data of the source
documents/corpora and carry their terms — see rule 1.
