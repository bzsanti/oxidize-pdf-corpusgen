#!/usr/bin/env bash
# Materialize the pinned Python toolchain (reportlab producer + pdfplumber
# oracle). Idempotent: recreates the venv only when the pin file changed.
# The manifest seals record requirements_sha256, so a run is reproducible
# iff it was built against this file (see docs/corpus-model.md).
set -euo pipefail
cd "$(dirname "$0")/.."

VENV=tools/.venv
REQ=tools/requirements.txt
STAMP="$VENV/.requirements-sha"
want=$(sha256sum "$REQ" | cut -d' ' -f1)

if [ -f "$STAMP" ] && [ "$(cat "$STAMP")" = "$want" ]; then
    echo "toolchain up to date ($want)"
    exit 0
fi

python3 -m venv "$VENV"
"$VENV/bin/pip" install --quiet --upgrade pip
"$VENV/bin/pip" install --quiet -r "$REQ"
echo "$want" > "$STAMP"
echo "toolchain materialized: $VENV ($want)"
