#!/usr/bin/env bash
# Runs the extension's client against a real Lima server (no mocks): API tokens, roles, revoking.
#
#   cargo build -p lima-server            # from the repo root
#   ./scripts/e2e-real-server.sh          # from extension/
#
# Starts the server on a throwaway library and database, with LIMA_ADMIN_PASSWORD set, runs
# src/lib/real-server.test.ts against it and stops only the process it started.
set -euo pipefail
cd "$(dirname "$0")/.."

BIN="${LIMA_SERVER_BIN:-../target/debug/lima-server}"
PORT="${LIMA_E2E_PORT:-6799}"
PASSWORD="e2e-admin-password"
DIR="$(mktemp -d)"
mkdir -p "$DIR/library" "$DIR/state" "$DIR/ui"

LIMA_SERVER_PORT="$PORT" LIMA_LIBRARY_DIR="$DIR/library" LIMA_STATE_DIR="$DIR/state" LIMA_UI_DIR="$DIR/ui" \
  LIMA_ADMIN_PASSWORD="$PASSWORD" "$BIN" >"$DIR/server.log" 2>&1 &
PID=$!
trap 'kill "$PID" 2>/dev/null || true; rm -rf "$DIR"' EXIT

for _ in $(seq 1 50); do
  curl -fs "http://127.0.0.1:$PORT/api/health" >/dev/null 2>&1 && break
  kill -0 "$PID" 2>/dev/null || { cat "$DIR/server.log" >&2; exit 1; }
  sleep 0.2
done

LIMA_E2E_URL="http://127.0.0.1:$PORT" LIMA_E2E_ADMIN_PASSWORD="$PASSWORD" LIMA_E2E_LOG="$DIR/server.log" \
  pnpm exec vitest run src/lib/real-server.test.ts
