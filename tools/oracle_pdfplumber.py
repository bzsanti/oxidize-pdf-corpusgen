#!/usr/bin/env python3
"""Independent text-layer oracle for sealed corpusgen artifacts (rule 4).

Given a sealed PDF and the pagespec recorded in its manifest, assert the PDF is
genuinely extractable using a parser from a THIRD codebase (pdfplumber over
pdfminer.six — separate from both writers, oxidize-pdf and reportlab):

  * every text-like block's content must appear, normalized (NFKC, whitespace
    stripped), in the recovered page text (reading order is NOT asserted here;
    that is the benchmark's job);
  * every non-empty table cell must appear, and the table region must carry
    drawn geometry (rects/lines) — structure, not just a text dump;
  * figure/equation blocks are image crops: no text truth expected, skipped.

Contract:
  argv: <pdf> <pagespec.json>
  stdout: one JSON verdict {"tool","version","engine","passed","detail"}
  exit 0: the oracle RAN (verdict may be passed=false, incl. "unparseable" on
          defect cells); non-zero: the oracle itself could not run.
"""
import html
import json
import logging
import sys
import unicodedata

logging.getLogger("pdfminer").setLevel(logging.ERROR)


def norm(s):
    """NFKC + drop ALL whitespace: adjacency-tolerant comparison for Latin and CJK."""
    return "".join(unicodedata.normalize("NFKC", s).split())


def visible_text(block):
    for key in ("text", "latex", "html"):
        v = block.get(key)
        if v:
            return v if key != "html" else strip_html(v)
    return ""


def strip_html(markup):
    out, tag = [], False
    for ch in markup:
        if ch == "<":
            tag = True
        elif ch == ">":
            tag = False
            out.append(" ")  # tag boundaries separate cell text
        elif not tag:
            out.append(ch)
    # Both producers decode HTML entities in GT table cells; the oracle must
    # judge the same visible text, not literal "&gt;" / "&#x27;".
    return html.unescape("".join(out))


def cell_texts(html):
    """Non-empty visible cell strings of a table html (tags are separators)."""
    parts = strip_html(html).split()
    return [p for p in parts if p.strip()]


TEXT_KINDS = {
    "title", "text", "header", "footer", "caption",
    "page_number", "footnote", "reference", "other",
}


def overlap(obj, box, pad=2.0):
    """pdfplumber objects use top-origin coords, same frame as pagespec bboxes."""
    x0, y0, x1, y1 = box
    return not (
        obj.get("x1", 0) < x0 - pad
        or obj.get("x0", 1 << 30) > x1 + pad
        or obj.get("bottom", 0) < y0 - pad
        or obj.get("top", 1 << 30) > y1 + pad
    )


def run(pdf_path, spec_path):
    import pdfplumber

    with open(spec_path, "rb") as f:
        spec = json.loads(f.read())

    try:
        with pdfplumber.open(pdf_path) as pdf:
            page_text = norm(
                "".join(
                    page.extract_text(insert_word_spaces=False) or ""
                    for page in pdf.pages
                )
            )
            rects = [r for p in pdf.pages for r in p.rects]
            lines = [r for p in pdf.pages for r in p.lines]
    except Exception as e:  # unparseable is a VERDICT, not an oracle crash
        return {
            "passed": False,
            "detail": f"unparseable by pdfplumber: {type(e).__name__}: {e}",
        }

    missing, geometry = [], []
    for block in spec.get("blocks", []):
        kind = block.get("kind")
        if kind in ("figure", "equation"):
            continue  # image crops: pixel truth, no text GT to assert
        if kind == "table" and block.get("html"):
            for cell in cell_texts(block["html"]):
                if norm(cell) and norm(cell) not in page_text:
                    missing.append(f"cell:{cell[:40]}")
            drawn = [
                o
                for o in rects + lines
                if overlap(o, block["bbox"])
            ]
            if not drawn:
                geometry.append(f"table@{block['bbox']}")
            continue
        want = norm(visible_text(block))
        if want and want not in page_text:
            missing.append(f"{kind}:{visible_text(block)[:40]}")

    problems = missing + [f"no drawn geometry: {g}" for g in geometry]
    if problems:
        shown = "; ".join(problems[:8])
        more = f" (+{len(problems) - 8} more)" if len(problems) > 8 else ""
        return {"passed": False, "detail": f"{len(problems)} check(s) failed: {shown}{more}"}
    n_blocks = len(spec.get("blocks", []))
    return {"passed": True, "detail": f"{n_blocks} block(s) verified against extracted text layer"}


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: oracle_pdfplumber.py <pdf> <pagespec.json>")
    import pdfplumber
    import pdfminer

    verdict = run(sys.argv[1], sys.argv[2])
    verdict = {
        "tool": "pdfplumber",
        "version": pdfplumber.__version__,
        "engine": f"pdfminer.six {pdfminer.__version__}",
        **verdict,
    }
    json.dump(verdict, sys.stdout)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
