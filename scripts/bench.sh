#!/usr/bin/env bash
# On-demand speed and memory benchmarks: your working tree against a base ref, as markdown tables
# to paste into a PR description. Runs on your machine only, never in CI. See docs/TESTING.md.
#
#   scripts/bench.sh [--quick] [--base <ref>] [filter]
#
#   --quick       one round instead of three (the speed verdicts are then only indicative)
#   --base <ref>  what to compare against, default origin/main
#   filter        a regex on the case ids (`<crate>/<area>/<case>`), e.g. `indexer/mesh`
#
# The base ref is built in a temporary git worktree that shares the cargo target dir with this
# one. Its tree gets the working tree's crates/bench copied over it (and is added to its
# workspace members if missing), so both sides run the very same benchmarks, even when the base
# is older than the benchmark crate. The base's own Cargo.lock keeps its dependencies; cargo only
# adds what the benches need. Benchmarks use only public API: if a change adds a function the
# benchmarks call, the base will not build.
#
# Env: LIMA_BENCH_CORPUS=/folder   also benchmark the real files found there
#      CARGO_TARGET_DIR            shared build dir (default: <repo>/target); fixtures and
#                                  results live in it, in bench-fixtures/ and bench-results/
set -euo pipefail

ROUNDS=3
BASE=origin/main
FILTER=""
while [ $# -gt 0 ]; do
  case "$1" in
    --quick) ROUNDS=1 ;;
    --base) BASE="${2:?--base needs a git ref}"; shift ;;
    -h|--help) sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    -*) echo "unknown option: $1 (see --help)" >&2; exit 2 ;;
    *) [ -z "$FILTER" ] || { echo "only one filter is accepted" >&2; exit 2; }; FILTER="$1" ;;
  esac
  shift
done

cd "$(git rev-parse --show-toplevel)"
ROOT="$PWD"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
mkdir -p "$TARGET"
export CARGO_TARGET_DIR="$(cd "$TARGET" && pwd)"
export LIMA_BENCH_FIXTURES="$CARGO_TARGET_DIR/bench-fixtures"
OUT="$CARGO_TARGET_DIR/bench-results"
BASE_TREE="$CARGO_TARGET_DIR/bench-base"

[ -x /usr/bin/time ] || { echo "/usr/bin/time is needed for peak RSS (apt install time)" >&2; exit 1; }
BASE_SHA="$(git rev-parse --verify --quiet "$BASE^{commit}")" || { echo "unknown base ref: $BASE" >&2; exit 1; }

log() { echo "[bench] $*" >&2; }

cleanup() {
  git worktree remove --force "$BASE_TREE" >/dev/null 2>&1 || true
  git worktree prune
}
trap cleanup EXIT
cleanup
rm -rf "$OUT"
mkdir -p "$OUT/speed" "$OUT/memory/base" "$OUT/memory/head"

# ---- the base tree, with this working tree's benchmark crate ----
log "base ${BASE} ($(git rev-parse --short "$BASE_SHA")) -> temporary worktree"
git worktree add --detach "$BASE_TREE" "$BASE_SHA" >/dev/null 2>&1
rm -rf "$BASE_TREE/crates/bench"
cp -r crates/bench "$BASE_TREE/crates/bench"
grep -q '"crates/bench"' "$BASE_TREE/Cargo.toml" ||
  sed -i 's#^members = \[#members = ["crates/bench", #' "$BASE_TREE/Cargo.toml"
grep -q '"crates/bench"' "$BASE_TREE/Cargo.toml" || { echo "could not add crates/bench to the base workspace" >&2; exit 1; }

# ---- build both ----
# Cargo names the artifacts of both trees alike (their paths are not part of the hash) and judges
# a crate fresh by file times, so a crate built for one tree could be taken as built for the
# other. So before each build the workspace's own crates that the benchmarks depend on are
# cleaned (third-party crates stay built and shared), and each side's executables are copied out
# right after its build. Head goes last, so what is left in target/release is the working tree's.
LOCAL_PKGS='
import json, sys
m = json.load(sys.stdin)
nodes = {n["id"]: n for n in m["resolve"]["nodes"]}
local = {p["id"]: p["name"] for p in m["packages"] if p["source"] is None}
todo = [i for i, name in local.items() if name == "lima-bench"]
seen = set()
while todo:
    i = todo.pop()
    if i not in seen:
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if d["pkg"] in local]
print(" ".join("-p " + local[i] for i in sorted(seen)))
'
build() { # <dir> <side>
  local json pkgs
  mkdir -p "$OUT/bin/$2"
  pkgs="$(cd "$1" && cargo metadata --format-version 1 2>/dev/null | python3 -c "$LOCAL_PKGS")"
  # shellcheck disable=SC2086 # word splitting of "-p a -p b" is intended
  (cd "$1" && cargo clean --release $pkgs 2>/dev/null) || true
  if ! json="$(cd "$1" && cargo bench -p lima-bench --no-run --message-format=json 2>"$OUT/build-$2.log")"; then
    cat "$OUT/build-$2.log" >&2
    echo "building the $2 benchmarks failed" >&2
    exit 1
  fi
  python3 -c '
import json, shutil, sys
for line in sys.stdin:
    try:
        m = json.loads(line)
    except ValueError:
        continue
    if m.get("reason") == "compiler-artifact" and m.get("executable") and m["target"]["kind"] == ["bench"]:
        shutil.copy(m["executable"], sys.argv[1] + "/" + m["target"]["name"])
' "$OUT/bin/$2" <<<"$json"
}
log "building base"
build "$BASE_TREE" base
log "building head (working tree)"
build "$ROOT" head
SPEED_BASE="$OUT/bin/base/speed" SPEED_HEAD="$OUT/bin/head/speed"
MEM_BASE="$OUT/bin/base/memory" MEM_HEAD="$OUT/bin/head/memory"
[ -x "$SPEED_BASE" ] && [ -x "$SPEED_HEAD" ] && [ -x "$MEM_BASE" ] && [ -x "$MEM_HEAD" ] ||
  { echo "the benchmark executables were not built" >&2; exit 1; }

# ---- the cases, and their fixtures (generated once, shared by both sides) ----
if [ -n "$FILTER" ]; then
  IDS="$("$MEM_HEAD" --list | grep -E -- "$FILTER" || true)"
else
  IDS="$("$MEM_HEAD" --list)"
fi
[ -n "$IDS" ] || { echo "no case matches '$FILTER'" >&2; exit 1; }
log "$(echo "$IDS" | wc -l) cases"
while IFS= read -r id; do "$MEM_HEAD" --prepare "$id" >&2; done <<<"$IDS"

# ---- speed: criterion, base and head alternating; the order flips on even rounds ----
speed() { # <side> <exe> <round>
  log "speed round $3/$ROUNDS: $1"
  CRITERION_HOME="$OUT/speed/r$3/$1" "$2" --bench --noplot ${FILTER:+"$FILTER"} >"$OUT/speed-$1-r$3.log" 2>&1 ||
    { tail -20 "$OUT/speed-$1-r$3.log" >&2; echo "speed run failed" >&2; exit 1; }
}
for round in $(seq 1 "$ROUNDS"); do
  if [ $((round % 2)) -eq 1 ]; then
    speed base "$SPEED_BASE" "$round"; speed head "$SPEED_HEAD" "$round"
  else
    speed head "$SPEED_HEAD" "$round"; speed base "$SPEED_BASE" "$round"
  fi
done

# ---- memory: one process per case and side, once ----
n=0
while IFS= read -r id; do
  n=$((n + 1))
  printf '%s\t%s\n' "$n" "$id" >>"$OUT/memory/ids.tsv"
  for side in base head; do
    exe="$MEM_BASE"; [ "$side" = head ] && exe="$MEM_HEAD"
    /usr/bin/time -v -o "$OUT/memory/$side/$n.time" "$exe" --run "$id" >"$OUT/memory/$side/$n.out" ||
      { echo "memory run failed: $side $id" >&2; exit 1; }
  done
  log "memory $n: $id"
done <<<"$IDS"

# ---- report ----
HEAD_LABEL="working tree @ $(git rev-parse --short HEAD)"
[ -z "$(git status --porcelain --untracked-files=no)" ] || HEAD_LABEL="$HEAD_LABEL + uncommitted changes"
python3 scripts/bench/summary.py --out "$OUT" --rounds "$ROUNDS" \
  --base "$BASE @ $(git rev-parse --short "$BASE_SHA")" --head "$HEAD_LABEL" | tee "$OUT/report.md"
log "report also in $OUT/report.md"
