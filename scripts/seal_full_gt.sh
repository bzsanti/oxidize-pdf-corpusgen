#!/usr/bin/env bash
# Seal every page of the pinned OmniDocBench v1.6 GT into the three clean cells.
# Resumable: an existing cell whose manifest passes qpdf + pdfplumber is not
# re-wrapped (important while C1 cross-run byte determinism is blocked on #962).
# All outputs are derived data under CORPUSGEN_ROOT (outside git, README rule 1).
set -uo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT="${CORPUSGEN_ROOT:-$HOME/datasets/corpusgen-runs/2026-12-25-gt-expansion}"
GT="${OMNIDOC_GT:-$HOME/repos/BelowZero/oxidizePdf/oxidize-pdf/target/omnidocbench-run-5.10.0-v16/v16-evaluation/OmniDocBench.json}"
export CORPUSGEN_IMAGE_ROOT="${CORPUSGEN_IMAGE_ROOT:-$HOME/datasets/omnidocbench-v1.6-aa1ee96/images}"
BIN="${CORPUSGEN_BIN:-$REPO/target/release/oxidize-pdf-corpusgen}"
EXAMPLE="${CORPUSGEN_EXAMPLE:-$REPO/target/release/examples/omnidoc_pagespec}"
FIRST="${FIRST:-0}"
LAST="${LAST:-980}"
CELLS=(${CORPUSGEN_CELLS:-text-page foreign-text-page text-page-modern})
LOG="$ROOT/seal_results.tsv"

mkdir -p "$ROOT"
if [[ ! -f "$LOG" ]]; then
  printf 'page\tcell\tstatus\tsha256\tdetail\n' >> "$LOG"
fi

total=$((LAST - FIRST + 1))
for ((i = FIRST; i <= LAST; i++)); do
  p="$ROOT/p$i"
  mkdir -p "$p"
  spec="$p/pagespec.json"
  if [[ ! -s "$spec" ]]; then
    if ! "$EXAMPLE" "$GT" "$i" "$spec" >/dev/null 2>&1; then
      for cell in "${CELLS[@]}"; do
        printf '%s\t%s\tFAIL_SPEC\t-\tpagespec extraction failed\n' "$i" "$cell" >> "$LOG"
      done
      continue
    fi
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
      if [[ "${CORPUSGEN_CHECK_ONLY:-0}" == "1" ]]; then
        if [[ ! -f "$out/document.pdf" ]]; then
          printf '%s\t%s\tFAIL_WRAP\t-\tmissing sealed artifact\n' "$i" "$cell" >> "$LOG"
          continue
        fi
      elif ! "$BIN" wrap "$cell" "$spec" "$out" >/dev/null 2>&1; then
        printf '%s\t%s\tFAIL_WRAP\t-\twrap failed\n' "$i" "$cell" >> "$LOG"
        continue
      fi
      check_out=$("$BIN" check "$out" --qpdf --oracle 2>&1)
    fi
    sha="$(sha256sum "$out/document.pdf" 2>/dev/null | cut -c1-16)"
    detail="$(printf '%s' "$check_out" | grep -E 'qpdf --check|pdfplumber text oracle' | tr '\n' '|' | sed 's/\t/ /g')"
    if printf '%s' "$check_out" | grep -q 'pdfplumber text oracle: pass' \
       && printf '%s' "$check_out" | grep -q 'qpdf --check: pass'; then
      printf '%s\t%s\tPASS\t%s\t%s\n' "$i" "$cell" "$sha" "$detail" >> "$LOG"
    else
      printf '%s\t%s\tFAIL_ORACLE\t%s\t%s\n' "$i" "$cell" "$sha" "$detail" >> "$LOG"
    fi
  done

  if (( (i - FIRST + 1) % 50 == 0 )) || (( i == LAST )); then
    echo "progress: $((i - FIRST + 1))/$total pages" >&2
  fi
done
echo "done: $LOG" >&2
