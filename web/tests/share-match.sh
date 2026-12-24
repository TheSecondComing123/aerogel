#!/usr/bin/env bash
# Run the unchanged baseline and experimental candidate sequentially on the same disposable CI runner.
set -euo pipefail
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
BASE_REV=${BASE_REV:-dd490388138f84d37736a3e7b6decd13af88e333}
[[ "$BASE_REV" =~ ^[0-9a-f]{40}$ ]] || { echo 'BASE_REV must be an exact commit' >&2; exit 1; }
: "${LIVEKIT_BIN:?Set LIVEKIT_BIN to the checksum-verified local LiveKit binary}"
LIVEKIT_BIN=$(realpath "$LIVEKIT_BIN"); export LIVEKIT_BIN
OUT=${OUT:-$(mktemp -d /tmp/aerogel-share-match-results.XXXXXX)}
mkdir -p "$OUT"; OUT=$(realpath "$OUT")
[[ ! -e "$OUT/baseline" && ! -e "$OUT/progressive" ]] || { echo 'Use a fresh output directory to preserve earlier evidence' >&2; exit 1; }
TMP=$(mktemp -d /tmp/aerogel-share-match.XXXXXX)
base="$TMP/baseline"
cleanup() { git -C "$repo" worktree remove --force "$base" 2>/dev/null || true; rmdir "$TMP" 2>/dev/null || true; }
trap cleanup EXIT
# Read-only fetch if shallow CI checkout omitted the pinned baseline.
if ! git -C "$repo" cat-file -e "$BASE_REV^{commit}"; then git -C "$repo" fetch --no-tags origin "$BASE_REV"; fi
git -C "$repo" worktree add --detach "$base" "$BASE_REV"
# Import benchmark instrumentation only. The old app, SDK patch and lockfile stay unchanged.
for name in share-perf.ts share-gate.ts share-netns.sh; do cp "$repo/web/tests/$name" "$base/web/tests/$name"; done
pnpm -C "$base/web" install --frozen-lockfile
printf 'baseline=%s\nprogressive=%s\n' "$(git -C "$base" rev-parse HEAD)" "$(git -C "$repo" rev-parse HEAD)" > "$OUT/revisions.txt"
export SHARE_CASES=${SHARE_CASES:-'scroll:450:60:1 coherent:500:60:0'}
export CONTROL_SECONDS=${CONTROL_SECONDS:-24} SHAPED_SECONDS=${SHAPED_SECONDS:-36} RECOVERY_SECONDS=${RECOVERY_SECONDS:-24}
export NETEM_SEED=${NETEM_SEED:-1729} STARTUP_EVIDENCE=1 SHARE_FPS=15
baseline=0; progressive=0; summary=0
(
  unset EXPECT_MAX_BITRATES EXPECT_MAX_FRAMERATES
  SHARE_PROFILE=baseline OUT="$OUT/baseline" bash "$base/web/tests/share-netns.sh"
) || baseline=$?
# Baseline failure is an experimental finding; do not skip the candidate.
(
  unset EXPECT_MAX_BITRATES EXPECT_MAX_FRAMERATES
  SHARE_PROFILE=progressive OUT="$OUT/progressive" bash "$repo/web/tests/share-netns.sh"
) || progressive=$?
printf 'baseline=%s\nprogressive=%s\n' "$baseline" "$progressive" | tee "$OUT/status.txt"
node "$repo/web/tests/share-match.ts" "$OUT" || summary=$?
# The candidate must pass its gates; comparison also requires valid matched baseline evidence.
# A documented baseline media failure is not an infrastructure failure and is not hidden.
if ((progressive || summary)); then exit 1; fi
