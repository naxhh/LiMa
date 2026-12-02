#!/usr/bin/env bash
# Runs the visual tests inside the official Playwright image.
#
# Baselines are renderer- and font-stack-specific. Generating them here (and in
# CI, which uses the same image) keeps local and CI snapshots identical.
#
#   ./scripts/visual.sh                     # normal: chromium, 1440 + 390
#   ./scripts/visual.sh --update-snapshots  # rewrite those baselines (review the diff!)
#   VISUAL_MODE=release ./scripts/visual.sh # release: chromium + firefox, 4 widths
#
# Override the engine with CONTAINER_ENGINE=docker|podman.
set -euo pipefail
cd "$(dirname "$0")/.."

MODE="${VISUAL_MODE:-normal}"
IMAGE="mcr.microsoft.com/playwright:v1.65.2-noble"
ENGINE="${CONTAINER_ENGINE:-}"
if [ -z "$ENGINE" ]; then
  if command -v docker >/dev/null 2>&1; then
    ENGINE=docker
  elif command -v podman >/dev/null 2>&1; then
    ENGINE=podman
  else
    echo "visual.sh: no docker or podman (set CONTAINER_ENGINE); running on this host, snapshots may differ from CI" >&2
    if [ "$MODE" = "release" ]; then pnpm exec playwright install firefox; fi
    exec pnpm exec playwright test "$@"
  fi
fi

MOUNT="$PWD:/work"
# SELinux hosts need the :z relabel on bind mounts.
[ "$ENGINE" = podman ] && MOUNT="$MOUNT:z"

# Keep the container's node_modules and pnpm store on named volumes: the host
# store path differs, and pnpm would otherwise recreate node_modules on every
# switch between container and local runs.
exec "$ENGINE" run --rm --ipc=host \
  -v "$MOUNT" \
  -v "lima-ui-visual-node-modules:/work/node_modules" \
  -v "lima-ui-visual-pnpm-store:/root/.local/share/pnpm/store" \
  -w /work \
  -e CI \
  -e VISUAL_MODE="$MODE" \
  "$IMAGE" \
  bash -lc 'set -e
    npm install -g pnpm@12.25.1 --silent
    pnpm install --frozen-lockfile --silent
    if [ "$VISUAL_MODE" = "release" ]; then pnpm exec playwright install firefox >/dev/null; fi
    pnpm build
    exec pnpm exec playwright test "$@"' bash "$@"
