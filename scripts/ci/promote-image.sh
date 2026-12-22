#!/usr/bin/env bash
# Promotes a release candidate image to a stable release WITHOUT rebuilding: the same manifest
# (the same digest) gets the tags X.Y.Z, X.Y and, when this is the newest stable release, latest.
#
#   scripts/ci/promote-image.sh <final-tag> <rc-tag> <is-newest: true|false>
#   scripts/ci/promote-image.sh v0.5.0 v0.5.0-rc.2 true
#
# DRY_RUN=true only prints what it would do. IMAGE overrides ghcr.io/naxhh/lima and DOCKER the
# command (the tests use a stub). Needs `docker buildx` and a login with write access to the image.
set -euo pipefail

FINAL_TAG="${1:?usage: promote-image.sh <final-tag> <rc-tag> <is-newest>}"
RC_TAG="${2:?usage: promote-image.sh <final-tag> <rc-tag> <is-newest>}"
NEWEST="${3:?usage: promote-image.sh <final-tag> <rc-tag> <is-newest>}"
IMAGE="${IMAGE:-ghcr.io/naxhh/lima}"
DOCKER="${DOCKER:-docker}"
DRY_RUN="${DRY_RUN:-false}"

version="${FINAL_TAG#v}"
rc_version="${RC_TAG#v}"
minor="${version%.*}"
tags=("$IMAGE:$version" "$IMAGE:$minor")
[ "$NEWEST" = true ] && tags+=("$IMAGE:latest")

tag_args=()
for t in "${tags[@]}"; do tag_args+=(-t "$t"); done

digest_of() { # image reference -> sha256:...
  "$DOCKER" buildx imagetools inspect "$1" --format '{{json .Manifest}}' | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["digest"])'
}

if [ "$DRY_RUN" = true ]; then
  echo "DRY RUN: would resolve the digest of $IMAGE:$rc_version and run:"
  echo "  $DOCKER buildx imagetools create ${tag_args[*]} $IMAGE@<that digest>"
  echo "DRY RUN: nothing was pushed (latest moves: $NEWEST)"
  exit 0
fi

digest="$(digest_of "$IMAGE:$rc_version")"
[ -n "$digest" ] || { echo "::error::cannot resolve $IMAGE:$rc_version (was the release candidate image pushed?)" >&2; exit 1; }
echo "release candidate $IMAGE:$rc_version is $digest"

"$DOCKER" buildx imagetools create "${tag_args[@]}" "$IMAGE@$digest"

# The promoted tags must be the very same artifact.
for t in "${tags[@]}"; do
  got="$(digest_of "$t")"
  if [ "$got" != "$digest" ]; then
    echo "::error::$t is $got, not the release candidate's $digest" >&2
    exit 1
  fi
  echo "ok   $t = $digest"
done
if [ "$NEWEST" != true ]; then
  echo "latest was left alone: a newer stable release exists."
fi
