#!/usr/bin/env python3
"""Foreign base renderer: pagespec JSON -> PDF via reportlab (C2 producer).

Same logical layout as `text-page` (reading order, bbox placement, table
structure, equation/figure crops), but every PDF-level choice is reportlab's
own: its TTFont subsetter, its /Type0 + /ToUnicode emitter, its content-stream
idiom. That independence is the point — oxidize-pdf must be measured against a
dialect it did not write (docs/corpus-model.md).

Contract (mirrors the Rust cells):
  stdin   : pagespec JSON (already validated by the caller)
  argv[1] : pinned font path (TTF)
  env     : CORPUSGEN_IMAGE_ROOT (optional) for figure/equation crops
  stdout  : PDF bytes
  stderr  : one-line JSON meta {"producer": ..., "version": ...}

Determinism: rl_config.invariant is set BEFORE any document is created, which
pins CreationDate and the file ID — foreign bases are byte-deterministic
across runs (the oxidize-pdf base cannot be, pending oxidizePdf#962).
"""
import io
import json
import os
import sys

from reportlab import rl_config

rl_config.invariant = 1  # set before creating any Canvas
import reportlab  # noqa: E402
from PIL import Image  # noqa: E402
from reportlab.lib.utils import ImageReader  # noqa: E402
from reportlab.pdfbase import pdfmetrics  # noqa: E402
from reportlab.pdfbase.ttfonts import TTFont  # noqa: E402
from reportlab.pdfgen import canvas as rl_canvas  # noqa: E402

FONT_NAME = "CellFont"


def single_line(text):
    """Sanitize control chars (pdfminer maps '\\t' to NUL) and join lines."""
    clean = "".join(" " if ch in "\t\r\x00" else ch for ch in text)
    return " ".join(line.strip() for line in clean.splitlines())


def fit_single_line(text, avail_w, preferred):
    """Largest font size <= preferred (min 2.0) whose single line fits avail_w."""
    fs = max(preferred, 2.0)
    avail_w = max(avail_w, 10.0)
    while pdfmetrics.stringWidth(text, FONT_NAME, fs) > avail_w and fs > 2.0:
        fs = max(fs * 0.9, 2.0)
    return fs


def norm_box(bbox, page_h):
    """Top-left px bbox -> (x, pdf_y_bottom, w, h) in PDF user space (1 px = 1 pt)."""
    x0, y0, x1, y1 = bbox
    return x0, page_h - y1, max(x1 - x0, 0.0), max(y1 - y0, 0.0)


def block_content(block):
    """Visible text of a text-like block (text, else latex, else stripped html)."""
    for key in ("text", "latex", "html"):
        val = block.get(key)
        if val:
            return val if key != "html" else strip_html(val)
    return ""


def strip_html(html):
    out, in_tag = [], False
    for ch in html:
        if ch == "<":
            in_tag = True
        elif ch == ">":
            in_tag = False
            out.append(" ")  # tag boundaries separate cell text
        elif not in_tag:
            out.append(ch)
    return " ".join("".join(out).split())


def parse_table(html):
    """Minimal HTML table -> grid rows of cell texts, honouring colspan/rowspan.

    Same shape as src/html_table.rs: the pagespec is the contract, not this
    parser — malformed markup may yield fewer rows, never a crash.
    """
    from html.parser import HTMLParser

    class Grid(HTMLParser):
        def __init__(self):
            super().__init__(convert_charrefs=True)
            self.rows, self.row, self.cell, self.span = [], [], None, {}
            self.in_cell = False

        def handle_starttag(self, tag, attrs):
            a = dict(attrs)
            if tag == "tr":
                if self.row is not None:
                    self.rows.append(self.row)
                self.row = []
            elif tag in ("td", "th"):
                self.in_cell, self.cell = True, []
                self.span = (
                    int(a.get("colspan", 1) or 1),
                    int(a.get("rowspan", 1) or 1),
                )
            elif tag == "br" and self.in_cell:
                self.cell.append(" ")

        def handle_endtag(self, tag):
            if tag in ("td", "th") and self.in_cell:
                cs, rs = self.span
                self.row.append(
                    {
                        "text": " ".join("".join(self.cell).split()),
                        "colspan": max(cs, 1),
                        "rowspan": max(rs, 1),
                    }
                )
                self.in_cell, self.cell = False, None
            elif tag == "tr" and self.row is not None:
                self.rows.append(self.row)
                self.row = []

        def handle_data(self, data):
            if self.in_cell:
                self.cell.append(data)

    g = Grid()
    g.feed(html)
    if g.row:
        g.rows.append(g.row)
    return g.rows


def table_grid(rows):
    """Flatten spans into a rectangular grid of texts (cells blank under spans).

    Mirrors src/html_table.rs placement: a cell occupies the next free column,
    and rowspan/colspan footprint blocks later cells.
    """
    if not rows:
        return []
    occupied = {}
    width = 0
    for r, row in enumerate(rows):
        col = 0
        for c in row:
            while (r, col) in occupied:
                col += 1
            for dr in range(c["rowspan"]):
                for dc in range(c["colspan"]):
                    occupied[(r + dr, col + dc)] = (
                        c["text"] if (dr, dc) == (0, 0) else ""
                    )
            col += c["colspan"]
        width = max(width, col)
    if width == 0:
        return []
    return [[occupied.get((r, c), "") for c in range(width)] for r in range(len(rows))]


def draw_table(c, page_h, bbox, html):
    grid = table_grid(parse_table(html))
    n = len(grid)
    m = max((len(r) for r in grid), default=0)
    if n == 0 or m == 0:
        return False
    x, y, w, h = norm_box(bbox, page_h)
    if w <= 0 or h <= 0:
        return False
    cw, rh = w / m, h / n
    clean = [[single_line(t) for t in row] for row in grid]
    # One font size for the whole table: every cell fits its equal-width column
    # as a single text run, so adjacent columns never overlap in extraction.
    fs = min(max(rh, 4.0), 18.0) * 0.7
    while any(
        pdfmetrics.stringWidth(t, FONT_NAME, fs) > cw - 4.0
        for row in clean
        for t in row
    ) and fs > 2.0:
        fs = max(fs * 0.9, 2.0)
    c.setFont(FONT_NAME, fs)
    c.setLineWidth(0.5)
    # Grid lines (reportlab draws them as its own content-stream objects).
    for i in range(n + 1):
        yy = y + h - i * rh
        c.line(x, yy, x + w, yy)
    for j in range(m + 1):
        xx = x + j * cw
        c.line(xx, y, xx, y + h)
    for r, row in enumerate(clean):
        for j, t in enumerate(row):
            if t:
                c.drawString(x + j * cw + 2.0, y + h - (r + 1) * rh + max(rh * 0.25, 2.0), t)
    return True


def draw_crop(c, page_h, bbox, img):
    """Equation/figure block -> crop of the source page image at the same rect."""
    x0, y0, x1, y1 = bbox
    iw, ih = img.size
    x = int(max(0, min(x0, iw)))
    y = int(max(0, min(y0, ih)))
    w = max(int(round(x1 - x0)), 0)
    h = max(int(round(y1 - y0)), 0)
    if w == 0 or h == 0 or x >= iw or y >= ih:
        return False
    w = min(w, iw - x)
    h = min(h, ih - y)
    crop = img.crop((x, y, x + w, y + h)).convert("RGB")
    # reportlab 5 expects an ImageReader, not a raw PIL image.
    c.drawImage(ImageReader(crop), x0, page_h - y1, width=w, height=h, mask=None)
    return True


def main():
    if len(sys.argv) != 2:
        sys.exit("usage: render_reportlab.py <font.ttf>  (pagespec on stdin)")
    spec = json.load(sys.stdin)
    page_w, page_h = float(spec["width"]), float(spec["height"])
    if page_w <= 0 or page_h <= 0 or not spec.get("blocks"):
        sys.exit("invalid pagespec (validated upstream: cannot happen)")

    pdfmetrics.registerFont(TTFont(FONT_NAME, sys.argv[1]))

    buf = io.BytesIO()
    c = rl_canvas.Canvas(buf, pagesize=(page_w, page_h))
    c.setFont(FONT_NAME, 12)

    image_root = os.environ.get("CORPUSGEN_IMAGE_ROOT")
    source_img = None
    if image_root:
        path = os.path.join(image_root, spec["page_id"])
        try:
            source_img = Image.open(path)
            source_img.load()
        except (OSError, ValueError):
            source_img = None

    for block in sorted(spec["blocks"], key=lambda b: b.get("order", 0)):
        kind = block.get("kind")
        bbox = block["bbox"]
        if kind in ("figure", "equation") and source_img is not None:
            if draw_crop(c, page_h, bbox, source_img):
                continue
        if kind == "table" and block.get("html"):
            if draw_table(c, page_h, bbox, block["html"]):
                continue
        line = single_line(block_content(block)).strip()
        if not line:
            continue
        box_h = max(bbox[3] - bbox[1], 0.0)
        fs = fit_single_line(
            line,
            min(bbox[2] - bbox[0], page_w - bbox[0]) - 4.0,
            min(max(box_h * 0.8, 4.0), 24.0),
        )
        c.setFont(FONT_NAME, fs)
        c.drawString(bbox[0], page_h - bbox[3] + 2.0, line)

    c.showPage()
    c.save()
    sys.stdout.buffer.write(buf.getvalue())
    sys.stderr.write(
        json.dumps({"producer": "reportlab", "version": reportlab.Version}) + "\n"
    )


if __name__ == "__main__":
    main()
