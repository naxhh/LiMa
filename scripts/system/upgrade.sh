#!/usr/bin/env bash
# Upgrade test (release candidates only): data written by the PREVIOUS stable release must survive
# being opened by the image that is about to be released.
#
#   scripts/system/upgrade.sh <new-image> <release-tag>      e.g. lima:ci v0.5.0-rc.1
#
# 1. The previous stable is the highest `v*` tag without a `-` below the tag being released
#    (scripts/ci/release.py previous-stable). Its image is ghcr.io/naxhh/lima:<version>.
# 2. That image is started on two named volumes and SEEDED with scripts/system/run.sh. The seeder
#    is the previous tag's own copy of scripts/system when the tag has one; when it does not (v0.4.0
#    predates the script) the CURRENT run.sh seeds the old image, which works while the old API is
#    compatible. The script says which one it used.
# 3. The old container is stopped (run.sh does that) and the NEW image is started on the SAME
#    volumes and VERIFIED by the current run.sh: the seeded project, tag, collection and files are
#    all there and the app still works.
#
# Releases before MIN_SEEDABLE (accounts, v0.4.0) cannot be seeded by run.sh: the test is skipped
# with a loud notice, not failed. The volumes are never removed until the end of this script;
# UPGRADE_KEEP=1 keeps them for debugging.
#
# Knobs (for tests): UPGRADE_REGISTRY_IMAGE (default ghcr.io/naxhh/lima), CONTAINER_ENGINE.
set -euo pipefail

NEW_IMAGE="${1:-}"
TAG="${2:-}"
if [ -z "$NEW_IMAGE" ] || [ -z "$TAG" ]; then
  echo "usage: upgrade.sh <new-image> <release-tag>" >&2
  exit 2
fi

MIN_SEEDABLE="0.4.0"
REGISTRY_IMAGE="${UPGRADE_REGISTRY_IMAGE:-ghcr.io/naxhh/lima}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

ENGINE="${CONTAINER_ENGINE:-}"
if [ -z "$ENGINE" ]; then
  if command -v docker >/dev/null 2>&1; then ENGINE=docker
  elif command -v podman >/dev/null 2>&1; then ENGINE=podman
  else echo "upgrade.sh: no docker or podman (set CONTAINER_ENGINE)" >&2; exit 2; fi
fi

summary() { [ -n "${GITHUB_STEP_SUMMARY:-}" ] && printf '%s\n' "$*" >>"$GITHUB_STEP_SUMMARY" || true; }

PREV_TAG="$(python3 scripts/ci/release.py previous-stable --prefix v --tag "$TAG")"
if [ -z "$PREV_TAG" ]; then
  echo "::warning::upgrade test SKIPPED: no stable release below $TAG, so there is nothing to upgrade from."
  summary "### Upgrade test" "" "**SKIPPED**: no stable release below $TAG."
  exit 0
fi
PREV="${PREV_TAG#v}"
if [ "$(printf '%s\n%s\n' "$MIN_SEEDABLE" "$PREV" | sort -V | head -n1)" != "$MIN_SEEDABLE" ]; then
  echo "::warning::upgrade test SKIPPED: the previous stable release is $PREV_TAG, older than $MIN_SEEDABLE (before accounts), and the seed script cannot seed it."
  summary "### Upgrade test" "" "**SKIPPED**: previous stable is $PREV_TAG, older than $MIN_SEEDABLE; run.sh cannot seed it."
  exit 0
fi
OLD_IMAGE="$REGISTRY_IMAGE:$PREV"

WORK="$(mktemp -d)"
LIB_VOLUME="lima-upgrade-$$-library"
STATE_VOLUME="lima-upgrade-$$-state"
cleanup() {
  status=$?
  if [ -n "${UPGRADE_KEEP:-}" ]; then
    echo "UPGRADE_KEEP: volumes $LIB_VOLUME and $STATE_VOLUME left behind" >&2
  else
    "$ENGINE" volume rm -f "$LIB_VOLUME" "$STATE_VOLUME" >/dev/null 2>&1 || true
  fi
  rm -rf "$WORK"
  return $status
}
trap cleanup EXIT

echo "upgrade.sh: $PREV_TAG ($OLD_IMAGE) -> $NEW_IMAGE"
"$ENGINE" pull "$OLD_IMAGE"

SEEDER="$ROOT/scripts/system/run.sh"
SEEDER_NOTE="the CURRENT scripts/system/run.sh ($PREV_TAG has no copy of it)"
if git cat-file -e "$PREV_TAG:scripts/system/run.sh" 2>/dev/null; then
  git archive "$PREV_TAG" scripts/system | tar -x -C "$WORK"
  SEEDER="$WORK/scripts/system/run.sh"
  SEEDER_NOTE="$PREV_TAG's own copy of scripts/system/run.sh"
fi
echo "upgrade.sh: seeding with $SEEDER_NOTE"

export SYSTEM_LIBRARY_VOLUME="$LIB_VOLUME" SYSTEM_STATE_VOLUME="$STATE_VOLUME"
echo
echo "=== seed $OLD_IMAGE ==="
bash "$SEEDER" "$OLD_IMAGE" seed
echo
echo "=== verify $NEW_IMAGE on the same volumes ==="
bash "$ROOT/scripts/system/run.sh" "$NEW_IMAGE" verify

summary "### Upgrade test" "" "**passed**: data seeded by $PREV_TAG ($OLD_IMAGE) with $SEEDER_NOTE was verified by the new image."
echo
echo "upgrade.sh: the data of $PREV_TAG survives in $NEW_IMAGE"
