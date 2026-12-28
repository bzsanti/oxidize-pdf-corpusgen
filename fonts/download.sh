#!/usr/bin/env bash
# Pin + materialize the fonts embedded by text-bearing cells.
#
#   bash fonts/download.sh              # ensure: fetch/repair into fonts/files/
#   bash fonts/download.sh --verify     # verify only; nonzero on any mismatch
#
# Determinism: manifest.json pins URL + sha256 + size for every font, so a
# corpus regenerated on another host gets byte-identical embedded fonts. The
# font binaries themselves live in fonts/files/ and are NEVER committed (the
# repo ships scripts + manifests, not third-party data).
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MANIFEST="${SCRIPT_DIR}/manifest.json"
DEST="${SCRIPT_DIR}/files"

sha256_file() {
    if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
    else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

MODE=${1:-ensure}
[[ -s "$MANIFEST" ]] || { echo "ERROR: no manifest.json at $MANIFEST" >&2; exit 1; }

# Emit "url<TAB>file<TAB>sha<TAB>size" per entry.
ENTRIES="$(python3 - "$MANIFEST" <<'PY'
import json,sys
for f in json.load(open(sys.argv[1]))["fonts"]:
    print(f"{f['url']}\t{f['file']}\t{f['sha256']}\t{f['size']}")
PY
)"

verify_all() {
    local bad=0
    while IFS=$'\t' read -r url file want size; do
        local out="${DEST}/${file}"
        if [[ ! -f "$out" ]]; then echo "  MISSING $file"; bad=1; continue; fi
        local got; got=$(sha256_file "$out")
        [[ "$got" == "$want" ]] || { echo "  SHA MISMATCH $file (got $got want $want)"; bad=1; }
    done <<< "$ENTRIES"
    return $bad
}

case "$MODE" in
    --verify)
        echo "=== fonts verify ==="
        verify_all && echo "fonts match manifest"
        ;;
    ensure|"")
        echo "=== fonts ensure (pinned) ==="
        mkdir -p "$DEST"
        while IFS=$'\t' read -r url file want size; do
            out="${DEST}/${file}"
            if [[ -f "$out" && "$(sha256_file "$out")" == "$want" ]]; then
                echo "  ok $file"; continue
            fi
            echo "  fetch $file <- $url"
            curl -fL --retry 3 --max-time 300 -o "$out" "$url"
            got=$(sha256_file "$out")
            [[ "$got" == "$want" ]] || { echo "ERROR: $file sha256 mismatch (got $got want $want)" >&2; exit 1; }
            [[ "$(wc -c < "$out")" == "$size" ]] || { echo "ERROR: $file size mismatch" >&2; exit 1; }
        done <<< "$ENTRIES"
        echo "fonts pinned under $DEST"
        ;;
    *)
        echo "usage: $0 [--verify]" >&2; exit 2;;
esac
