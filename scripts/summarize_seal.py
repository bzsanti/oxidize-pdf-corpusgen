#!/usr/bin/env python3
"""Summarize the last status per (page, cell) from seal_results.tsv.

Usage: scripts/summarize_seal.py <seal_results.tsv>
Reads the durable corpus log outside git; prints counts by status and cell,
plus the most common failure details (evidence, not a gate).
"""
import collections
import csv
import sys

path = sys.argv[1]
last = {}
with open(path, newline="", encoding="utf-8") as f:
    for row in csv.DictReader(f, delimiter="\t"):
        last[(row["page"], row["cell"])] = row

by_status = collections.Counter(r["status"] for r in last.values())
by_cell = collections.defaultdict(collections.Counter)
for (_, cell), row in last.items():
    by_cell[cell][row["status"]] += 1

pages = {p for p, _ in last}
print(f"entries={len(last)} distinct_pages={len(pages)}")
print("status:", dict(by_status))
for cell, counts in sorted(by_cell.items()):
    print(f"  {cell}: {dict(counts)}")

fails = [r for r in last.values() if r["status"] != "PASS"]
if fails:
    print(f"\nfailures ({len(fails)}):")
    reasons = collections.Counter()
    for r in fails:
        detail = r["detail"].split("FAIL —", 1)[-1].strip() if "FAIL —" in r["detail"] else r["status"]
        reasons[detail.split(";")[0][:90]] += 1
    for reason, n in reasons.most_common(15):
        print(f"  {n:5d}  {reason}")
    print("\nfirst failing pages:", sorted({int(r["page"]) for r in fails})[:30])
