# oxidize-pdf-corpusgen

Deterministic PDF corpus factory: wraps **pinned third-party document images**
into **spec-controlled PDF variants** with sealed provenance, so parser and
recovery behaviour can be measured against a ground truth that exists before
the PDF does. Companion to [oxidize-pdf](https://github.com/bzsanti/oxidizePdf);
a measuring instrument, not a product component. Status: **v0.x, schema
unstable**.

## Why this exists

Public extraction corpora force a compromise: real documents whose structure
you cannot control (CUAD), or synthetic documents whose ground truth is the
generator's own belief (self-confirmation). By taking an image that some
competition already annotated and *only* choosing its PDF container, you keep
the external ground truth (the exact encoded stream) and gain container
control: codec, page geometry, xref shape, encryption, and injected defects
mapped to specific parser recovery paths.

## The rules (they are the point)

1. **The code is MIT; the outputs are not.** Generated PDFs are derivative
   data of the source images (ICDAR/CC BY, PMC-derived publisher images, …).
   They inherit the source terms. This repository publishes generator, cell
   schemas and manifests — never generated corpora containing third-party
   images. Every artifact directory carries a `manifest.json` provenance
   sidecar (source sha256, cell + version, generator version, pinned date);
   published results must cite the source corpus with it.
2. **No axis without evidence.** A cell variant is implemented only when a
   real case demands it (JPX ← bzsanti/oxidizePdf#950, `/Rotate` ← #910,
   xref/object-stream containers ← scanner tools in the wild, each defect
   class ← the specific recovery branch it targets). Planned axes live in the
   roadmap below, never as half-wired code paths (the #903/#931 lesson:
   advertise nothing the build cannot do).
3. **Passthrough, never re-encode.** The source image stream is embedded
   byte-identical (asserted in tests). If the tool re-encoded, the ground
   truth would be ours, not the corpus's.
4. **External oracles judge structure.** `check --qpdf` runs qpdf over the
   output; a missing tool is recorded as *skipped*, never as pass. When the
   grid grows, pdfium/veraPDF join as independent validators. The library
   that is being tested never certifies the fixture alone.

Determinism: generation pins the logical creation date, so all non-clock bytes
are stable. Byte-identical **regeneration across runs** is blocked by
[oxidizePdf#962](https://github.com/bzsanti/oxidizePdf/issues/962) (every
public save path re-stamps `ModDate` at write time); until it lands, artifacts
are sealed once at generation time (the manifest binds their sha256) and the
cross-run check in `tests/smoke.rs` is `#[ignore]`d against that issue rather
than quietly dropped.

## Using it

```sh
cargo run -- cells
cargo run -- wrap jpeg-image-page receipt.jpg out/receipt-001/
cargo run -- check out/receipt-001/ --qpdf
```

`wrap` writes `document.pdf` + `manifest.json` into the output directory;
`check` re-verifies every sealed sha256 (optionally through qpdf and records
the result in the manifest).

## Consuming it (known clients)

- **oxidizePdf#950** (JPX): this generator is the fixture source its
  acceptance criteria demand ("decoded output validated against an
  independent oracle") — build the JPX cell first, decide decoder
  build-vs-adopt after.
- **oxidizePdf#948** (enterprise benchmark): the image-container corpora
  (SROIE/CORD/PubTables) get PDF faces for container-level claims; text
  metrics from those remain OCR-seam claims, never parser claims.
- **oxidizePdf T6/fuzz**: generative complement to mutation fuzzing —
  fuzzing asks "does it crash?", cells ask "does it recover, and what does
  it return?"

## Roadmap (axes, each needing its evidence case)

| Axis | Values | Evidence |
| --- | --- | --- |
| codec | DCT ✓ v0; JPX, JBIG2, CCITT, Flate/raw | #950, JBG-14 fixtures, scanner corpora |
| container | clean ✓ v0; xref stream, object streams, linearized, incremental update | field corpora where naive writers fail |
| geometry | full-page ✓ v0; /Rotate 90/180/270, CropBox≠MediaBox, multi-page stitching | #910, receipt/photo mixes |
| security | plain ✓ v0; RC4-40, AES-128 recipient | encrypted-archive corpora (coordinate after #642) |
| defect | none ✓ v0; broken xref, dangling refs, truncated stream lengths, bad fonts | mapped one-to-one to recovery branches in the parser |

## License

MIT (this code). Generated artifacts are derivative data of their source
corpora and carry their terms — see rule 1.
