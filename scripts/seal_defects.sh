#!/usr/bin/env bash
# Seal the C3 defect axis over every page of the pinned OmniDocBench v1.6 GT.
# 8 implemented defect cells (4 mutations x 2 base families in BASE_IDS) x 981
# pages = 7.848 PDFs, under the same durable CORPUSGEN_ROOT as the clean seal
# (derived data, README rule 1).
#
# Resumable: an existing cell whose manifest passes `check --qpdf --oracle` is
# kept; CORPUSGEN_FORCE=1 re-wraps everything. Defect cells are NOT gated on
# qpdf/pdfplumber verdicts (README rule 4): `check` records what each oracle
# saw, and acceptance is scored on oxidize-pdf's recovery side.
set -uo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT="${CORPUSGEN_ROOT:-$HOME/datasets/corpusgen-runs/2026-12-25-gt-expansion}"
export CORPUSGEN_IMAGE_ROOT="${CORPUSGEN_IMAGE_ROOT:-$HOME/datasets/omnidocbench-v1.6-aa1ee96/images}"
BIN="${CORPUSGEN_BIN:-$REPO/target/release/oxidize-pdf-corpusgen}"
FIRST="${FIRST:-0}"
LAST="${LAST:-980}"
CELLS=(${CORPUSGEN_CELLS:-text-page-missing-eof text-page-truncated text-page-corrupt-xref text-page-invalid-header foreign-text-page-missing-eof foreign-text-page-truncated foreign-text-page-corrupt-xref foreign-text-page-invalid-header})
LOG="$ROOT/defect_results.tsv"

mkdir -p "$ROOT"
if [[ ! -f "$LOG" ]]; then
  printf 'page\tcell\tstatus\tsha256\tqpdf_exit\toracle\tqpdf_detail\n' >> "$LOG"
fi

total=$((LAST - FIRST + 1))
for ((i = FIRST; i <= LAST; i++)); do
  p="$ROOT/p$i"
  spec="$p/pagespec.json"
  if [[ ! -s "$spec" ]]; then
    for cell in "${CELLS[@]}"; do
      printf '%s\t%s\tFAIL_SPEC\t-\t-\t-\tmissing pagespec\n' "$i" "$cell" >> "$LOG"
    done
    continue
  fi

  for cell in "${CELLS[@]}"; do
    out="$p/$cell"
    check_out=""
    if [[ "${CORPUSGEN_FORCE:-0}" != "1" && -f "$out/manifest.json" && -f "$out/document.pdf" ]]; then
      check_out=$("$BIN" check "$out" --qpdf --oracle 2>&1)
      if [[ $? -ne 0 ]]; then
        check_out=""
      fi
    fi
    if [[ -z "$check_out" ]]; then
      if ! "$BIN" wrap "$cell" "$spec" "$out" >/dev/null 2>&1; then
        printf '%s\t%s\tFAIL_WRAP\t-\t-\t-\twrap failed\n' "$i" "$cell" >> "$LOG"
        continue
      fi
      check_out=$("$BIN" check "$out" --qpdf --oracle 2>&1)
      if [[ $? -ne 0 ]]; then
        printf '%s\t%s\tFAIL_CHECK\t-\t-\t-\tcheck failed\n' "$i" "$cell" >> "$LOG"
        continue
      fi
    fi
    sha="$(sha256sum "$out/document.pdf" 2>/dev/null | cut -c1-16)"
    qpdf_line="$(printf '%s' "$check_out" | grep 'qpdf --check:' | head -1)"
    oracle_line="$(printf '%s' "$check_out" | grep 'pdfplumber text oracle:' | head -1)"
    qpdf_exit="$(printf '%s' "$qpdf_line" | sed -n 's/.*exit \([0-9-]*\).*/\1/p')"
    [[ -n "$qpdf_exit" ]] || qpdf_exit="-"
    if printf '%s' "$oracle_line" | grep -q 'pdfplumber text oracle: pass'; then
      oracle="pass"
    else
      oracle="fail"
    fi
    qpdf_detail="$(printf '%s' "$qpdf_line" | sed 's/\t/ /g')"
    printf '%s\t%s\tOK\t%s\t%s\t%s\t%s\n' "$i" "$cell" "$sha" "$qpdf_exit" "$oracle" "$qpdf_detail" >> "$LOG"
  done

  if (( (i - FIRST + 1) % 50 == 0 )) || (( i == LAST )); then
    echo "progress: $((i - FIRST + 1))/$total pages" >&2
  fi
done
echo "done: $LOG" >&2
