#!/usr/bin/env bash
# System tier: runs a built LiMa image as a real process and checks it end to end over HTTP.
#
#   scripts/system/run.sh <image>                 # smoke (default), on throwaway volumes
#   scripts/system/run.sh <image> smoke           # seed, restart, verify, watcher, thumbnail
#   scripts/system/run.sh <image> seed            # create the data below on the volumes
#   scripts/system/run.sh <image> verify          # assert that data is there and the app works
#
# Needs docker or podman (override with CONTAINER_ENGINE), curl and base64. Nothing forces it on a
# dev: build an image (`docker build -t lima:dev .`) and run it by hand.
#
# Volumes. `smoke` creates throwaway volumes and removes them. `seed` and `verify` use the volumes
# named by SYSTEM_LIBRARY_VOLUME and SYSTEM_STATE_VOLUME (created when missing) and never remove
# them, so they can run in two steps, even against two different images:
#
#   SYSTEM_LIBRARY_VOLUME=lib SYSTEM_STATE_VOLUME=state scripts/system/run.sh lima:old seed
#   SYSTEM_LIBRARY_VOLUME=lib SYSTEM_STATE_VOLUME=state scripts/system/run.sh lima:new verify
#
# The seed/verify contract. The release upgrade test (phase P6) seeds an OLD image with the OLD
# release's copy of this script and verifies the NEW image with the NEW copy, so the names below
# are a contract: never rename them, only add to them (new names go into `seed` and `verify` of
# the same change, and `verify` of a release must not require data its predecessor's `seed` did
# not create).
#
#   admin password    first start: LIMA_ADMIN_PASSWORD=system-first-password
#                     `seed` changes it (the forced change) to system-changed-password
#   project           "System Seed Project", folder system-seed-project, tag system-seed,
#                     files seed-cover.png (main image) and seed-model.stl, uploaded with tus
#   collection        "System Seed Collection", holding the project
#
# `verify` signs in with system-changed-password and checks all of the above: the project, its
# tag, collection and both files (the STL byte for byte), the thumbnail of the main image, and
# that creating a project still works. It never changes the seeded data.
#
# Other knobs: SYSTEM_KEEP=1 keeps the container and the volumes it made, for debugging.
set -euo pipefail

IMAGE="${1:-}"
COMMAND="${2:-smoke}"
if [ -z "$IMAGE" ] || ! [[ "$COMMAND" =~ ^(smoke|seed|verify)$ ]]; then
  echo "usage: run.sh <image> [smoke|seed|verify]" >&2
  exit 2
fi

ENGINE="${CONTAINER_ENGINE:-}"
if [ -z "$ENGINE" ]; then
  if command -v docker >/dev/null 2>&1; then ENGINE=docker
  elif command -v podman >/dev/null 2>&1; then ENGINE=podman
  else echo "run.sh: no docker or podman (set CONTAINER_ENGINE)" >&2; exit 2; fi
fi

FIRST_PASSWORD="system-first-password"
PASSWORD="system-changed-password"
PROJECT_NAME="System Seed Project"
PROJECT_FOLDER="system-seed-project"
TAG="system-seed"
COLLECTION="System Seed Collection"
COVER="seed-cover.png"
MODEL="seed-model.stl"

WORK="$(mktemp -d)"
JAR="$WORK/cookies"
NAME="lima-system-$$"
URL=""
LIB_VOLUME="${SYSTEM_LIBRARY_VOLUME:-}"
STATE_VOLUME="${SYSTEM_STATE_VOLUME:-}"
CREATED_VOLUMES=()

# --- Fixtures, made at run time -------------------------------------------------------------

# A 16x16 red PNG.
png_fixture() {
  echo 'iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFklEQVR42mO4o6FBEmIY1TCqYfhqAAAyBCwQhCQ/2gAAAABJRU5ErkJggg==' | base64 -d >"$1"
}

# A tetrahedron as ASCII STL, 4 triangles.
stl_fixture() {
  cat >"$1" <<'STL'
solid tetra
facet normal 0 0 -1
outer loop
vertex 0 0 0
vertex 0 10 0
vertex 10 0 0
endloop
endfacet
facet normal 0 -1 0
outer loop
vertex 0 0 0
vertex 10 0 0
vertex 0 0 10
endloop
endfacet
facet normal -1 0 0
outer loop
vertex 0 0 0
vertex 0 0 10
vertex 0 10 0
endloop
endfacet
facet normal 1 1 1
outer loop
vertex 10 0 0
vertex 0 10 0
vertex 0 0 10
endloop
endfacet
endsolid tetra
STL
}

png_fixture "$WORK/$COVER"
stl_fixture "$WORK/$MODEL"

# --- Output ---------------------------------------------------------------------------------

STEP=0
step() { STEP=$((STEP + 1)); printf '\n[%s] %s\n' "$STEP" "$*"; }
ok() { printf '  ok   %s\n' "$*"; }
fail() {
  printf '  FAIL %s\n' "$*" >&2
  echo "--- container log (last 40 lines) ---" >&2
  "$ENGINE" logs --tail 40 "$NAME" >&2 2>&1 || true
  exit 1
}

# --- Container ------------------------------------------------------------------------------

cleanup() {
  status=$?
  if [ -n "${SYSTEM_KEEP:-}" ]; then
    echo "SYSTEM_KEEP: container $NAME and volumes ${CREATED_VOLUMES[*]:-(none made)} left behind; files in $WORK" >&2
    return
  fi
  "$ENGINE" rm -f "$NAME" >/dev/null 2>&1 || true
  for v in "${CREATED_VOLUMES[@]:-}"; do [ -n "$v" ] && "$ENGINE" volume rm -f "$v" >/dev/null 2>&1 || true; done
  rm -rf "$WORK"
  return $status
}
trap cleanup EXIT

ensure_volume() { # name; smoke's volumes are remembered so they are removed at the end
  "$ENGINE" volume inspect "$1" >/dev/null 2>&1 || {
    "$ENGINE" volume create "$1" >/dev/null
    if [ "$COMMAND" = smoke ]; then CREATED_VOLUMES+=("$1"); fi
  }
}

if [ "$COMMAND" = smoke ]; then
  LIB_VOLUME="$NAME-library"
  STATE_VOLUME="$NAME-state"
elif [ -z "$LIB_VOLUME" ] || [ -z "$STATE_VOLUME" ]; then
  echo "run.sh $COMMAND: set SYSTEM_LIBRARY_VOLUME and SYSTEM_STATE_VOLUME" >&2
  exit 2
fi
ensure_volume "$LIB_VOLUME"
ensure_volume "$STATE_VOLUME"

# Starts a new container on the volumes and waits for /api/health. The host port is chosen by the
# engine and can differ after a restart, so it is read back every time.
start_container() {
  "$ENGINE" rm -f "$NAME" >/dev/null 2>&1 || true
  "$ENGINE" run -d --name "$NAME" -p 127.0.0.1::6767 \
    -v "$LIB_VOLUME:/library" -v "$STATE_VOLUME:/state" \
    -e LIMA_ADMIN_PASSWORD="$FIRST_PASSWORD" \
    "$IMAGE" >/dev/null
  local hostport
  hostport="$("$ENGINE" port "$NAME" 6767/tcp | head -n1)"
  URL="http://127.0.0.1:${hostport##*:}"
  rm -f "$JAR"
  for _ in $(seq 1 60); do
    curl -fsS "$URL/api/health" >/dev/null 2>&1 && return 0
    [ "$("$ENGINE" inspect -f '{{.State.Running}}' "$NAME")" = true ] || fail "the container exited before /api/health answered"
    sleep 1
  done
  fail "/api/health did not answer in 60s"
}

# Stops the container and checks that lima-server shut down on SIGTERM: it exits with 0 well
# before the engine's timeout, instead of being killed (exit 137) when it runs out.
stop_container() {
  local started=$SECONDS code
  "$ENGINE" stop -t 8 "$NAME" >/dev/null 2>&1
  code="$("$ENGINE" inspect -f '{{.State.ExitCode}}' "$NAME")"
  [ "$code" = 0 ] || fail "lima-server did not shut down on SIGTERM (exit code $code)"
  [ $((SECONDS - started)) -le 5 ] || fail "stopping the container took $((SECONDS - started))s"
  ok "stopped on SIGTERM in $((SECONDS - started))s"
  "$ENGINE" rm "$NAME" >/dev/null
}

# --- HTTP -----------------------------------------------------------------------------------

# api METHOD PATH [JSON]: prints the body, fails on a non-2xx. The Origin header is what a
# browser sends; the server refuses cookie-authenticated writes without it.
api() {
  local method=$1 path=$2 body=${3:-}
  local args=(-sS -f -X "$method" -b "$JAR" -c "$JAR" -H "Origin: $URL")
  [ -n "$body" ] && args+=(-H 'Content-Type: application/json' -d "$body")
  curl "${args[@]}" "$URL$path"
}

# Picks a field out of a JSON object without jq: json_get '<json>' key (top-level, string/bool).
json_get() { printf '%s' "$1" | grep -o "\"$2\":[^,}]*" | head -n1 | sed -E 's/^[^:]*:"?//; s/"$//'; }

login() { # password -> the /api/auth/login body
  rm -f "$JAR"
  api POST /api/auth/login "{\"username\":\"admin\",\"password\":\"$1\"}"
}

# Uploads a file into a bundle with tus (creation, then one PATCH) and returns when it is stored.
tus_upload() { # bundle_id file
  local bundle=$1 file=$2 name length location
  name="$(basename "$file")"
  length="$(wc -c <"$file" | tr -d ' ')"
  location="$(curl -sS -f -i -X POST -b "$JAR" -H "Origin: $URL" -H 'Tus-Resumable: 1.0.0' \
    -H "Upload-Length: $length" \
    -H "Upload-Metadata: bundle_id $(printf '%s' "$bundle" | base64 -w0),filename $(printf '%s' "$name" | base64 -w0)" \
    "$URL/api/uploads" | tr -d '\r' | sed -n 's/^[Ll]ocation: *//p')"
  [ -n "$location" ] || fail "tus: no Location for $name"
  curl -sS -f -X PATCH -b "$JAR" -H "Origin: $URL" -H 'Tus-Resumable: 1.0.0' \
    -H 'Content-Type: application/offset+octet-stream' -H 'Upload-Offset: 0' \
    --data-binary "@$file" "$URL${location#"$URL"}" >/dev/null
}

# retry SECONDS description command...: runs the command until it succeeds.
retry() {
  local seconds=$1 what=$2
  shift 2
  for _ in $(seq 1 "$seconds"); do
    "$@" >/dev/null 2>&1 && return 0
    sleep 1
  done
  fail "$what (gave up after ${seconds}s)"
}

# --- Checks ---------------------------------------------------------------------------------

check_health() {
  step "/api/health answers"
  local body
  body="$(curl -fsS "$URL/api/health")" || fail "/api/health"
  [ "$(json_get "$body" db)" = true ] || fail "health says the database is down: $body"
  ok "health: $body"
  curl -fsS "$URL/" | grep -qi '<div id="root"' || fail "the UI index.html is not served at /"
  ok "the UI is served at /"
}

seed() {
  step "sign in as admin and change the first password"
  local me
  me="$(login "$FIRST_PASSWORD")" || fail "cannot sign in with LIMA_ADMIN_PASSWORD (are these volumes already seeded?)"
  [ "$(json_get "$me" must_change_password)" = true ] || fail "the first sign in did not ask for a password change: $me"
  # Everything but the password change is refused until it is done.
  if api GET /api/projects >/dev/null 2>&1; then fail "the API worked before the forced password change"; fi
  api POST /api/auth/change-password "{\"current_password\":\"$FIRST_PASSWORD\",\"new_password\":\"$PASSWORD\"}" >/dev/null
  me="$(login "$PASSWORD")" || fail "cannot sign in with the new password"
  [ "$(json_get "$me" must_change_password)" = false ] || fail "must_change_password is still set: $me"
  ok "admin signed in, changed the password, signed in again"

  step "create a project and upload two files with tus"
  local project bundle project_id
  project="$(api POST /api/projects "{\"name\":\"$PROJECT_NAME\",\"tags\":[\"$TAG\"]}")" || fail "create project"
  project_id="$(json_get "$project" id)"
  bundle="$(json_get "$(api POST /api/bundles/new)" id)"
  [ -n "$project_id" ] && [ -n "$bundle" ] || fail "no project or bundle id"
  tus_upload "$bundle" "$WORK/$COVER"
  tus_upload "$bundle" "$WORK/$MODEL"
  api POST "/api/projects/$project_id/import" "{\"bundle_id\":\"$bundle\",\"new_main_image\":\"$COVER\"}" >/dev/null || fail "import the bundle"
  ok "project $project_id has the uploaded files"

  step "put the project in a collection"
  local collection
  collection="$(json_get "$(api POST /api/collections "{\"name\":\"$COLLECTION\"}")" id)"
  [ -n "$collection" ] || fail "create collection"
  api POST "/api/collections/$collection/projects" "{\"project_id\":\"$project_id\"}" >/dev/null || fail "add the project to the collection"
  ok "collection $collection"
}

# The seeded project as the list endpoint reports it. Prints its detail JSON.
seeded_detail() {
  local id
  id="$(api GET "/api/projects?query=$(printf '%s' "$PROJECT_NAME" | sed 's/ /%20/g')" | grep -o '"id":"[^"]*"' | head -n1 | sed -E 's/"id":"//; s/"$//')"
  [ -n "$id" ] || return 1
  api GET "/api/projects/$id"
}

verify() {
  step "sign in with the changed password"
  local me detail
  me="$(login "$PASSWORD")" || fail "cannot sign in as admin with $PASSWORD"
  [ "$(json_get "$me" must_change_password)" = false ] || fail "the admin must change the password again: $me"
  ok "signed in without a password change"

  step "the seeded project is there, with its tag, collection and files"
  detail="$(seeded_detail)" || fail "the project \"$PROJECT_NAME\" is not in the library"
  for needle in "\"name\":\"$PROJECT_NAME\"" "\"folder_path\":\"$PROJECT_FOLDER\"" "\"name\":\"$TAG\"" "\"name\":\"$COLLECTION\"" "\"file_path\":\"$COVER\"" "\"file_path\":\"$MODEL\""; do
    case "$detail" in *"$needle"*) ;; *) fail "the project detail has no $needle: $detail" ;; esac
  done
  ok "name, folder, tag, collection and both files are in the project"

  step "the files are served unchanged"
  curl -fsS -b "$JAR" "$URL/media/library/$PROJECT_FOLDER/$MODEL" -o "$WORK/served.stl" || fail "download $MODEL"
  cmp -s "$WORK/served.stl" "$WORK/$MODEL" || fail "$MODEL changed on its way through the server"
  ok "$MODEL is byte for byte the uploaded file"

  step "the main image has a thumbnail"
  local project_id main_image
  project_id="$(json_get "$detail" id)"
  main_image="$(json_get "$detail" main_image_id)"
  [ -n "$main_image" ] && [ "$main_image" != null ] || fail "the project has no main image: $detail"
  retry 60 "the thumbnail of the main image" thumbnail_is_jpeg "$project_id" "$main_image"
  ok "thumbnail of $COVER is a JPEG"

  step "the library still accepts new projects"
  api POST /api/projects '{"name":"System Verify Probe"}' >/dev/null || fail "create a project"
  ok "created a project"
}

# asset_id DETAIL_JSON FILE: the id of the asset with that file name.
asset_id() { printf '%s' "$1" | grep -o "\"id\":\"[^\"]*\",\"file_path\":\"$2\"" | head -n1 | sed -E 's/"id":"([^"]*)".*/\1/'; }

thumbnail_is_jpeg() { # project_id asset_id
  curl -fsS -b "$JAR" "$URL/media/thumbs/$1/$2.jpg" -o "$WORK/thumb.jpg" &&
    [ "$(head -c3 "$WORK/thumb.jpg" | od -An -tx1 | tr -d ' \n')" = ffd8ff ]
}

# A folder dropped into the library becomes a project once the watcher's quiet period (5s) is over.
watcher() {
  step "a folder dropped into the library is picked up by the watcher"
  local folder=system-watched
  for f in "$COVER" "$MODEL"; do
    # Written elsewhere first and moved in whole, so the watcher never sees half a file.
    "$ENGINE" exec -i "$NAME" sh -c "cat > /tmp/drop && mkdir -p /library/$folder && mv /tmp/drop /library/$folder/$f" <"$WORK/$f"
  done
  local detail=""
  for _ in $(seq 1 90); do
    detail="$(api GET "/api/projects?query=$folder" 2>/dev/null || true)"
    case "$detail" in *'"asset_count":2'*) break ;; esac
    sleep 1
  done
  case "$detail" in *'"asset_count":2'*) ;; *) fail "the watcher did not index $folder in 90s: $detail" ;; esac
  ok "$folder became a project with 2 files"

  step "the dropped model gets a rendered thumbnail"
  local id stl
  id="$(printf '%s' "$detail" | grep -o '"id":"[^"]*"' | head -n1 | sed -E 's/"id":"//; s/"$//')"
  stl="$(asset_id "$(api GET "/api/projects/$id")" "$MODEL")"
  [ -n "$id" ] && [ -n "$stl" ] || fail "no ids for $folder"
  retry 90 "a thumbnail for the dropped model" thumbnail_is_jpeg "$id" "$stl"
  ok "$MODEL of $folder has a thumbnail"
}

# --- Run ------------------------------------------------------------------------------------

echo "run.sh $COMMAND: $IMAGE with $ENGINE (volumes $LIB_VOLUME, $STATE_VOLUME)"
start_container
check_health
case "$COMMAND" in
  seed) seed ;;
  verify) verify ;;
  smoke)
    seed
    step "restart the container on the same volumes"
    stop_container
    start_container
    ok "back up at $URL"
    check_health
    verify
    watcher
    ;;
esac
printf '\nrun.sh %s: all checks passed\n' "$COMMAND"
