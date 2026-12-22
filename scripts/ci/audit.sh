#!/usr/bin/env bash
# Dependency audit: `cargo audit` for Cargo.lock, and `pnpm audit --prod` (high and critical fail)
# for ui/ and extension/. Documented ignores live in .cargo/audit.toml; there are none for pnpm.
#
#   scripts/ci/audit.sh                  # audit everything (release candidates, manual runs)
#   scripts/ci/audit.sh --since <rev>    # only what changed: a lockfile that is not in
#                                        # `git diff <rev> HEAD` is not audited, and when none
#                                        # changed this passes at once (pull requests)
#
# Needs cargo-audit and pnpm on the PATH. Prints a summary to $GITHUB_STEP_SUMMARY when set.
set -uo pipefail

SINCE=""
if [ "${1:-}" = "--since" ]; then
  SINCE="${2:?--since needs a git revision}"
elif [ $# -gt 0 ]; then
  echo "usage: audit.sh [--since <rev>]" >&2
  exit 2
fi

cd "$(dirname "$0")/../.."

want_rust=1 want_ui=1 want_ext=1
if [ -n "$SINCE" ]; then
  if changed="$(git diff --name-only "$SINCE" HEAD 2>/dev/null)"; then
    want_rust=0 want_ui=0 want_ext=0
    grep -qx 'Cargo.lock' <<<"$changed" && want_rust=1
    grep -qx 'ui/pnpm-lock.yaml' <<<"$changed" && want_ui=1
    grep -qx 'extension/pnpm-lock.yaml' <<<"$changed" && want_ext=1
    if [ $((want_rust + want_ui + want_ext)) -eq 0 ]; then
      echo "No lockfile changed since $SINCE (Cargo.lock, ui/pnpm-lock.yaml, extension/pnpm-lock.yaml): nothing to audit."
      [ -n "${GITHUB_STEP_SUMMARY:-}" ] && echo "Dependency audit: no lockfile changed, nothing to audit." >>"$GITHUB_STEP_SUMMARY"
      exit 0
    fi
  else
    echo "::notice::cannot diff against '$SINCE'; auditing everything"
  fi
fi

failed=()
rows=()

run() { # label command...
  local label=$1
  shift
  echo
  echo "=== $label ==="
  if "$@"; then
    rows+=("| $label | pass |")
  else
    rows+=("| $label | **FAIL** |")
    failed+=("$label")
  fi
}

[ "$want_rust" = 1 ] && run "cargo audit (Cargo.lock)" cargo audit
[ "$want_ui" = 1 ] && run "pnpm audit --prod (ui)" bash -c 'cd ui && pnpm audit --prod --audit-level high'
[ "$want_ext" = 1 ] && run "pnpm audit --prod (extension)" bash -c 'cd extension && pnpm audit --prod --audit-level high'

if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
  {
    echo "### Dependency audit"
    echo
    echo "| Check | Result |"
    echo "|-------|--------|"
    printf '%s\n' "${rows[@]}"
  } >>"$GITHUB_STEP_SUMMARY"
fi

if [ ${#failed[@]} -gt 0 ]; then
  echo
  echo "::error::Dependency audit failed: ${failed[*]}. Upgrade the dependency, or add a documented ignore to .cargo/audit.toml (cargo only)."
  exit 1
fi
echo
echo "Dependency audit passed."
