#!/usr/bin/env bash
# Creates a bundle, uploads FILES into it (tus) and prints `{"id": "<bundle id>"}`.
set -euo pipefail
API_BASE="${API_BASE:-http://localhost:6767/api}"
FILES=(
  "$HOME/Descargas/ColumnSupport.3mf"
  "$HOME/Descargas/disc.stl"
  "$HOME/Descargas/pexels-francesco-ungaro-1526713.jpg"
)

b64() { printf %s "$1" | base64 -w0; }

for f in "${FILES[@]}"; do
    [[ -r "$f" ]] || { echo "Missing/unreadable file: $f" >&2; exit 1; }
done

bundle_id="$(curl -fsS -X POST "$API_BASE/bundles/new" | jq -r .id)"
for f in "${FILES[@]}"; do
    upload_url="$(curl -fsS -o /dev/null -w '%header{location}' -X POST "$API_BASE/uploads" \
        -H 'Tus-Resumable: 1.0.0' \
        -H "Upload-Length: $(stat -c %s "$f")" \
        -H "Upload-Metadata: bundle_id $(b64 "$bundle_id"),filename $(b64 "$(basename "$f")")")"
    curl -fsS -o /dev/null -X PATCH "${API_BASE%/api}$upload_url" \
        -H 'Tus-Resumable: 1.0.0' \
        -H 'Upload-Offset: 0' \
        -H 'Content-Type: application/offset+octet-stream' \
        -T "$f"
done

jq -n --arg id "$bundle_id" '{id: $id}'
