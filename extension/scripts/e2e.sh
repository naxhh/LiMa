#!/usr/bin/env bash
# Runs the Playwright tests inside the official Playwright image, the one CI uses.
#
# The visual baselines are renderer- and font-stack-specific, so they are made (and compared)
# in the same image as CI. Pass Playwright arguments through:
#
#   ./scripts/e2e.sh                                  # integration and visual
#   ./scripts/e2e.sh --project=visual                 # one project
#   ./scripts/e2e.sh --project=visual --update-snapshots   # rewrite the baselines (review the diff!)
#
# Override the engine with CONTAINER_ENGINE=docker|podman. Keep the image version in sync with
# `@playwright/test` in package.json and with .github/workflows/extension.yml.
set -euo pipefail
cd "$(dirname "$0")/.."

IMAGE="mcr.microsoft.com/playwright:v1.65.2-noble"
ENGINE="${CONTAINER_ENGINE:-}"
if [ -z "$ENGINE" ]; then
  if command -v docker >/dev/null 2>&1; then
    ENGINE=docker
  elif command -v podman >/dev/null 2>&1; then
    ENGINE=podman
  else
    echo "e2e.sh: no docker or podman (set CONTAINER_ENGINE); running on this host, screenshots may differ from CI" >&2
    pnpm build:e2e
    exec pnpm exec playwright test "$@"
  fi
fi

MOUNT="$PWD:/work"
# SELinux hosts need the :z relabel on bind mounts.
[ "$ENGINE" = podman ] && MOUNT="$MOUNT:z"

exec "$ENGINE" run --rm --ipc=host \
  -v "$MOUNT" \
  -v "lima-extension-e2e-node-modules:/work/node_modules" \
  -v "lima-extension-e2e-pnpm-store:/root/.local/share/pnpm/store" \
  -w /work \
  -e CI \
  "$IMAGE" \
  bash -lc 'set -e
    npm install -g pnpm@12.25.1 --silent
    pnpm install --frozen-lockfile --silent
    pnpm build:e2e
    exec pnpm exec playwright test "$@"' bash "$@"
