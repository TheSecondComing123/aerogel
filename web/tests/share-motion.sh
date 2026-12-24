#!/usr/bin/env bash
# Disposable CI host only: synthetic 60 fps input, real encrypted browser media.
# Baseline and motion are built serially on the same runner. No default feature toggle.
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${OUT:?Set output directory}"
: "${LIVEKIT_BIN:?Set verified LiveKit executable}"
mkdir -p "$OUT"
OUT=$(realpath "$OUT")
base=dd490388138f84d37736a3e7b6decd13af88e333
backup=$(mktemp -d)
paths=(web/src/lib/call.svelte.ts web/src/lib/screen.ts)
for path in "${paths[@]}"; do cp "$path" "$backup/$(basename "$path")"; done
restore() {
  for path in "${paths[@]}"; do cp "$backup/$(basename "$path")" "$path"; done
}
cleanup() {
  if [ -n "${web_pid:-}" ]; then kill "$web_pid" 2>/dev/null || true; fi
  if [ -n "${sfu_pid:-}" ]; then kill "$sfu_pid" 2>/dev/null || true; fi
  restore
  rm -rf "$backup"
}
trap cleanup EXIT
export LIVEKIT_URL=ws://127.0.0.1:7880 LIVEKIT_API_KEY=devkey LIVEKIT_API_SECRET=secret
export SITE=http://127.0.0.1:5173
"$LIVEKIT_BIN" --dev --config dev/livekit.yaml --bind 127.0.0.1 > "$OUT/livekit.log" 2>&1 &
sfu_pid=$!
wait_for() {
  for retry in $(seq 1 45); do
    if curl -sS --max-time 2 "$1" >/dev/null 2>&1; then return; fi
    sleep 1
  done
  curl -sS --max-time 2 "$1" >/dev/null
}
wait_for http://127.0.0.1:7880
google-chrome --version | tee "$OUT/browser.txt"
lscpu > "$OUT/cpu.txt"
# Real local canvas probe (RTC counters are fixtures); quantify adjacent pixel change separately.
(cd web && SHARE_FPS=60 SHARE_WORKLOAD=fullmotion SECONDS=3 node tests/share-perf.ts --probe) > "$OUT/fullmotion-canvas-probe.jsonl" 2> "$OUT/fullmotion-canvas-probe.stderr"
status=0
for variant in baseline motion; do
  if [ "$variant" = baseline ]; then
    for path in "${paths[@]}"; do git show "$base:$path" > "$path"; done
    export SHARE_PROFILE=baseline
    unset EXPECT_MAX_BITRATES EXPECT_MAX_FRAMERATES
  else
    restore
    # Activate only this disposable build's already-defined motion profile.
    python3 - <<'PY'
from pathlib import Path
p = Path('web/src/lib/call.svelte.ts')
s = p.read_text()
old = 'screenProfile(kit.VideoPreset)'
assert s.count(old) == 1, 'motion fixture cannot identify exact profile call'
p.write_text(s.replace(old, 'screenProfile(kit.VideoPreset, true)'))
PY
    export SHARE_PROFILE=progressive EXPECT_MAX_BITRATES=16000000,1500000,200000 EXPECT_MAX_FRAMERATES=60,30,15
  fi
  pnpm -C web build > "$OUT/$variant-build.log" 2>&1
  (cd web && HOST=127.0.0.1 PORT=5173 ORIGIN="$SITE" exec node build/index.js) > "$OUT/$variant-web.log" 2>&1 &
  web_pid=$!
  wait_for "$SITE"
  for workload in scroll fullmotion; do
    rc=0
    (cd web && SHARE_FPS=60 SHARE_WORKLOAD="$workload" EXPECT_SIMULCAST=1 EXPECT_FULL_CONTROL=1 SECONDS=24 node tests/share-perf.ts) > "$OUT/$variant-$workload.jsonl" 2> "$OUT/$variant-$workload.stderr" || rc=$?
    echo "$rc" > "$OUT/$variant-$workload.exit"
    if [ "$rc" -ne 0 ]; then status=1; fi
    tail -3 "$OUT/$variant-$workload.jsonl"
  done
  kill "$web_pid" 2>/dev/null || true
  wait "$web_pid" 2>/dev/null || true
  web_pid=
done
python3 web/tests/share-motion-summary.py "$OUT" | tee "$OUT/summary.jsonl"
exit "$status"
