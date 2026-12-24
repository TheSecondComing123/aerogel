#!/usr/bin/env bash
# Same progressive app, same host and exact cases; compare the SFU's documented BWE modes only.
set -euo pipefail
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
: "${LIVEKIT_BIN:?Set LIVEKIT_BIN to the checksum-verified local LiveKit 1.14.1 binary}"
LIVEKIT_BIN=$(realpath "$LIVEKIT_BIN"); export LIVEKIT_BIN
OUT=${OUT:-$(mktemp -d /tmp/aerogel-bwe-results.XXXXXX)}
mkdir -p "$OUT"; OUT=$(realpath "$OUT")
if [[ -n $(find "$OUT" -mindepth 1 -print -quit) ]]; then echo 'Use an empty output directory' >&2; exit 1; fi
BWE_REPEATS=${BWE_REPEATS:-2}; [[ "$BWE_REPEATS" =~ ^[1-3]$ ]]
# Both modes use the same app and exact caps. Alternate run order to reduce warm-host/order effects.
export SHARE_PROFILE=progressive SHARE_FPS=15 NETEM_SEED=${NETEM_SEED:-1729}
export SHARE_CASES='scroll:450:60:1 coherent:500:60:0'
export CONTROL_SECONDS=${CONTROL_SECONDS:-24} SHAPED_SECONDS=${SHAPED_SECONDS:-36} RECOVERY_SECONDS=45
# Evidence mode is identical in both variants; default avoids PNG copying overhead during this BWE experiment.
export STARTUP_EVIDENCE=${STARTUP_EVIDENCE:-0}
unset EXPECT_MAX_BITRATES EXPECT_MAX_FRAMERATES
printf '%s\n' "$(git -C "$repo" rev-parse HEAD)" > "$OUT/revision.txt"
printf 'repeat,mode,status\n' > "$OUT/status.csv"
status=0
for ((n=1; n<=BWE_REPEATS; n++)); do
  order=(remote send); if ((n % 2 == 0)); then order=(send remote); fi
  for mode in "${order[@]}"; do
    result=0
    SFU_BWE_MODE="$mode" OUT="$OUT/r$n-$mode" bash "$repo/web/tests/share-netns.sh" || result=$?
    printf '%s,%s,%s\n' "$n" "$mode" "$result" | tee -a "$OUT/status.csv"
    if ((result)); then status=1; fi
  done
done
python3 "$repo/web/tests/share-bwe-summary.py" "$OUT" || status=1
exit "$status"
