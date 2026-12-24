#!/usr/bin/env bash
# Disposable verified CI checkout only. Restore all temporary variants even on error.
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${OUT:?Set output directory}" "${LIVEKIT_BIN:?Set official LiveKit executable}"
mkdir -p "$OUT"; OUT=$(realpath "$OUT")
backup=$(mktemp -d)
paths=(web/src/lib/screen.ts web/src/lib/call.svelte.ts)
for path in "${paths[@]}"; do cp "$path" "$backup/$(basename "$path")"; done
restore() { for path in "${paths[@]}"; do cp "$backup/$(basename "$path")" "$path"; done; }
cleanup() {
  if [ -n "${web_pid:-}" ]; then kill "$web_pid" 2>/dev/null || true; fi
  if [ -n "${sfu_pid:-}" ]; then kill "$sfu_pid" 2>/dev/null || true; fi
  restore; rm -rf "$backup"
}
trap cleanup EXIT
export LIVEKIT_URL=ws://127.0.0.1:7990 LIVEKIT_API_KEY=devkey LIVEKIT_API_SECRET=secret
export SITE=http://127.0.0.1:7993 SFU=http://127.0.0.1:7990
# Same server codec list and transport for every variant. No deployed config is edited.
sed '1iport: 7990' dev/livekit.yaml | sed '/^rtc:/a\  tcp_port: 7991\n  udp_port: 7992' > "$backup/livekit.yaml"
printf '    - mime: video/vp9\n    - mime: video/av1\n' >> "$backup/livekit.yaml"
"$LIVEKIT_BIN" --dev --config "$backup/livekit.yaml" --bind 127.0.0.1 > "$OUT/livekit.log" 2>&1 &
sfu_pid=$!
wait_for() {
  for _ in $(seq 1 45); do curl -sS --max-time 2 "$1" >/dev/null 2>&1 && return; sleep 1; done
  curl -sS --max-time 2 "$1" >/dev/null
}
wait_for "$SFU"
git rev-parse HEAD > "$OUT/revision.txt"
google-chrome --version > "$OUT/browser.txt"
lscpu > "$OUT/cpu.txt"
(cd web && SHARE_FPS=60 SHARE_WORKLOAD=fullmotion SECONDS=3 node tests/share-perf.ts --probe) > "$OUT/local-fixture-only.jsonl" 2> "$OUT/local-fixture-only.stderr"
status=0
# Counterbalance H264 order on alternate repetitions; codec alternatives are optional.
for rep in $(seq 1 "${REPS:-2}"); do
  if [ $((rep % 2)) -eq 1 ]; then variants=(h264-single h264-triple); else variants=(h264-triple h264-single); fi
  if [ "${ALTERNATES:-1}" = 1 ]; then variants+=(vp9-single av1-single); fi
  for variant in "${variants[@]}"; do
    restore
    codec=${variant%-*}; mode=${variant#*-}
    export DIAGNOSTIC_CODEC="$codec"
    python3 - "$codec" "$mode" <<'PY'
from pathlib import Path
import sys
codec, mode = sys.argv[1:]
assert codec in {'h264', 'vp9', 'av1'} and mode in {'single', 'triple'}
p = Path('web/src/lib/call.svelte.ts')
s = p.read_text()
for old, new in [('screenProfile(kit.VideoPreset)', 'screenProfile(kit.VideoPreset, true)'), ('dynacast: true', 'dynacast: false')]:
    assert s.count(old) == 1
    s = s.replace(old, new)
p.write_text(s)
p = Path('web/src/lib/screen.ts')
s = p.read_text()
assert s.count("videoCodec: 'h264'") == 1 and s.count('simulcast: true') == 1
s = s.replace("videoCodec: 'h264'", f"videoCodec: '{codec}'")
if mode == 'single':
    s = s.replace('simulcast: true', 'simulcast: false')
    # Prevent the SDK's default VP9/AV1 scalable encoding from becoming a hidden second experiment.
    if codec != 'h264':
        s = s.replace("backupCodec: false,", "backupCodec: false,\n\t\tscalabilityMode: 'L1T1',")
p.write_text(s)
PY
    if [ "$mode" = triple ]; then
      export SHARE_PROFILE=progressive EXPECT_MAX_BITRATES=16000000,1500000,200000 EXPECT_MAX_FRAMERATES=60,30,15
    else
      export SHARE_PROFILE=single EXPECT_MAX_BITRATES=16000000 EXPECT_MAX_FRAMERATES=60
    fi
    name="$rep-$variant"
    pnpm -C web build > "$OUT/$name-build.log" 2>&1
    (cd web && HOST=127.0.0.1 PORT=7993 ORIGIN="$SITE" exec node build/index.js) > "$OUT/$name-web.log" 2>&1 &
    web_pid=$!
    wait_for "$SITE"
    for workload in scroll fullmotion; do
      rc=0
      (cd web && SHARE_FPS=60 SHARE_WORKLOAD="$workload" EXPECT_FULL_CONTROL=1 SECONDS="${SECONDS_PER_TEST:-24}" node tests/share-perf.ts) > "$OUT/$name-$workload.jsonl" 2> "$OUT/$name-$workload.stderr" || rc=$?
      echo "$rc" > "$OUT/$name-$workload.exit"
      if [ "$rc" -ne 0 ] && [ "$codec" = h264 ]; then status=1; fi
    done
    kill "$web_pid" 2>/dev/null || true; wait "$web_pid" 2>/dev/null || true; web_pid=
  done
done
restore
python3 web/tests/share-codec-summary.py "$OUT" | tee "$OUT/summary.jsonl"
exit "$status"
