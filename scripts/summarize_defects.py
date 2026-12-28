#!/usr/bin/env python3
"""Summarize the last status per (page, cell) from defect_results.tsv.

Usage: scripts/summarize_defects.py <defect_results.tsv>
Reads the durable corpus log outside git; prints counts by cell, status,
qpdf exit code and pdfplumber oracle verdict (evidence, not a gate).
"""
import collections
import csv
import sys

path = sys.argv[1]
last = {}
with open(path, newline="", encoding="utf-8") as f:
    for row in csv.DictReader(f, delimiter="\t"):
        last[(row["page"], row["cell"])] = row

rows = list(last.values())
by_cell = collections.defaultdict(collections.Counter)
for r in rows:
    by_cell[r["cell"]]["status=" + r["status"]] += 1
    by_cell[r["cell"]]["qpdf=" + r["qpdf_exit"]] += 1
    by_cell[r["cell"]]["oracle=" + r["oracle"]] += 1

print(f"entries={len(rows)} distinct_pages={len({p for p, _ in last})}")
print("status:", dict(collections.Counter(r["status"] for r in rows)))
for cell, counts in sorted(by_cell.items()):
    print(f"  {cell}: {dict(counts)}")
