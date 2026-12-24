#!/usr/bin/env bash
# Disposable hosted CI only; temporary profile variants, no production changes.
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${OUT:?Set output directory}" "${LIVEKIT_BIN:?Set verified local LiveKit executable}"
mkdir -p "$OUT"; OUT=$(realpath "$OUT")
[[ -z $(find "$OUT" -mindepth 1 -print -quit) ]] || { echo "Use an empty output directory" >&2; exit 1; }
backup=$(mktemp -d)
paths=(web/src/lib/call.svelte.ts)
for path in "${paths[@]}"; do cp "$path" "$backup/$(basename "$path")"; done
restore() { for path in "${paths[@]}"; do cp "$backup/$(basename "$path")" "$path"; done; }
# Reserved listener state is an acceptance gate, not just HTTP readiness.
declare -A START_TIMES=() SEEN_PIDS=()
sfu_pid= web_pid= name=
start_time() {
  local stat rest
  local -a fields
  stat=$(cat "/proc/$1/stat") || return
  rest=${stat##*) }
  # After comm (which may contain spaces/parens), state is field 3 and starttime is field 22.
  read -ra fields <<< "$rest"
  [[ ${#fields[@]} -ge 20 && ${fields[0]} != Z && ${fields[19]} =~ ^[0-9]+$ ]] || return 1
  printf '%s' "${fields[19]}"
}
remember_pid() {
  local pid=$1 role=$2 stamp
  stamp=$(start_time "$pid") || return 1
  START_TIMES[$pid]=$stamp
  [[ -z ${SEEN_PIDS[$pid]:-} ]] || { echo "PID $pid was reused; refusing ambiguous process identity" >&2; return 1; }
  SEEN_PIDS[$pid]=$stamp
  printf '%s,%s,%s\n' "$role" "$pid" "$stamp" >> "$OUT/$name-processes.csv"
}
owned_alive() {
  local pid=$1 actual
  [[ -n ${START_TIMES[$pid]:-} ]] || return 1
  actual=$(start_time "$pid" 2>/dev/null) || return 1
  [[ "$actual" == "${START_TIMES[$pid]}" ]]
}
listeners() {
  sudo -n ss -H -antup '( sport = :7994 or sport = :7995 or sport = :7996 or sport = :7997 )' | awk '$1 == "udp" || ($1 == "tcp" && $2 == "LISTEN")'
}
require_empty() {
  local phase=$1 snapshot
  snapshot=$(listeners 2>"$OUT/$name-listeners-$phase.stderr") || { echo "Could not inspect reserved ports ($phase)" >&2; return 1; }
  printf '%s\n' "$snapshot" > "$OUT/$name-listeners-$phase.log"
  [[ -z "$snapshot" ]] || { echo "Reserved listeners occupied ($phase); refusing stale-server measurement" >&2; return 1; }
}
require_listener() {
  local snapshot=$1 transport=$2 port=$3 pid=$4
  # All rows on this protocol/port must name only this exact owner (not merely at least one matching listener).
  awk -v p="$port" -v proto="$transport" -v owner="pid=$pid," '
    $1 == proto && $5 ~ ":" p "$" {
      if (!index($0, owner)) { bad=1; next }
      row=$0
      while (match(row, /pid=[0-9]+,/)) {
        if (substr(row, RSTART, RLENGTH) != owner) bad=1
        row=substr(row,RSTART+RLENGTH)
      }
      found=1
    } END { exit !(found && !bad) }' <<< "$snapshot" ||
    { echo "Port $port/$transport not exclusively owned by launched PID $pid" >&2; return 1; }
}
prove_listeners() {
  local phase=$1 snapshot
  snapshot=$(listeners 2>"$OUT/$name-listeners-$phase.stderr") || { echo "Could not inspect reserved ports ($phase)" >&2; return 1; }
  printf '%s\n' "$snapshot" > "$OUT/$name-listeners-$phase.log"
  owned_alive "$sfu_pid" && owned_alive "$web_pid" || return 1
  require_listener "$snapshot" tcp 7994 "$sfu_pid" && require_listener "$snapshot" tcp 7995 "$sfu_pid" &&
    require_listener "$snapshot" udp 7996 "$sfu_pid" && require_listener "$snapshot" tcp 7997 "$web_pid" || return 1
  # Refuse unexpected protocol/port listeners within the reserved ranges, too.
  awk '$1 == "tcp" && $5 ~ /:(7994|7995|7997)$/ {next} $1 == "udp" && $5 ~ /:7996$/ {next} {bad=1} END {exit bad}' <<< "$snapshot"
}
stop_owned() {
  local pid=$1
  if owned_alive "$pid"; then
    kill -TERM "$pid" 2>/dev/null || true
    for _ in $(seq 1 25); do owned_alive "$pid" || break; sleep 0.2; done
    if owned_alive "$pid"; then kill -KILL "$pid" 2>/dev/null || true; fi
    for _ in $(seq 1 10); do owned_alive "$pid" || break; sleep 0.2; done
  fi
  if kill -0 "$pid" 2>/dev/null; then echo "PID $pid remained alive or its identity changed; refusing to kill or wait" >&2; return 1; fi
  wait "$pid" 2>/dev/null || true
}
stop_trial() {
  local result=0
  if [[ -n "$web_pid" ]]; then stop_owned "$web_pid" && web_pid= || result=1; fi
  if [[ -n "$sfu_pid" ]]; then stop_owned "$sfu_pid" && sfu_pid= || result=1; fi
  require_empty after || result=1
  return "$result"
}
cleanup() {
  local status=$? result=0
  trap - EXIT
  set +e
  if [[ -n "$name" && ( -n "$web_pid" || -n "$sfu_pid" ) ]]; then
    stop_trial || result=1
    printf 'failed\n' > "$OUT/$name.isolation"
  fi
  restore || result=1
  rm -rf "$backup"
  if ((result)); then status=1; fi
  exit "$status"
}
trap cleanup EXIT
sudo -n true
command -v ss >/dev/null
export LIVEKIT_URL=ws://127.0.0.1:7994 LIVEKIT_INTERNAL_URL=http://127.0.0.1:7994 LIVEKIT_API_KEY=devkey LIVEKIT_API_SECRET=secret
export SITE=http://127.0.0.1:7997 SFU=http://127.0.0.1:7994
# Same loopback configuration and pinned H264-only codec list for each independent SFU.
sed '1iport: 7994' dev/livekit.yaml | sed '/^rtc:/a\  tcp_port: 7995\n  udp_port: 7996' > "$backup/livekit.yaml"
wait_for() {
  local url=$1 pid=$2
  for _ in $(seq 1 45); do
    owned_alive "$pid" || return 1
    if curl -sS --max-time 2 "$url" >/dev/null 2>&1; then return; fi
    sleep 1
  done
  return 1
}
git rev-parse HEAD > "$OUT/revision.txt"
google-chrome --version > "$OUT/browser.txt"
lscpu > "$OUT/cpu.txt"
for height in 1080 1440; do
  (cd web && SHARE_HEIGHT="$height" SHARE_FPS=60 SHARE_WORKLOAD=fullmotion SECONDS=3 node tests/share-perf.ts --probe) > "$OUT/fixture-$height.jsonl" 2> "$OUT/fixture-$height.stderr"
done
export DIAGNOSTIC_CODEC=h264 SHARE_PROFILE=progressive EXPECT_MAX_FRAMERATES=60,30,15
status=0
for rep in $(seq 1 "${REPS:-2}"); do
  if [ $((rep % 2)) -eq 1 ]; then heights=(1440 1080); else heights=(1080 1440); fi
  for height in "${heights[@]}"; do
    restore
    bitrate=16000000
    if [ "$height" = 1080 ]; then bitrate=9000000; fi
    export EXPECT_MAX_BITRATES="$bitrate,1500000,200000"
    # Compare the actual explicit candidate profiles, not a duplicate temporary policy.
    # Apply aerogel-profile-policy.patch first. The only temporary change is selection.
    python3 - "$height" <<'PYMODE'
from pathlib import Path
import sys
mode = 'motion' if int(sys.argv[1]) == 1080 else 'motion-1440'
profile = Path('web/src/lib/screen.ts').read_text()
assert "type ShareMode" in profile and "'motion-1440'" in profile, 'explicit motion profile policy required'
p = Path('web/src/lib/call.svelte.ts')
s = p.read_text()
old = 'screenProfile(kit.VideoPreset)'
assert s.count(old) == 1, 'expected original experimental default call'
p.write_text(s.replace(old, f"screenProfile(kit.VideoPreset, '{mode}')"))
PYMODE
    pnpm -C web build > "$OUT/$rep-$height-build.log" 2>&1
    for workload in scroll fullmotion; do
      name="$rep-$height-$workload"
      # A fresh SFU *and* app process for every trial; no prior bandwidth/join state.
      printf 'failed\n' > "$OUT/$name.isolation"
      require_empty before
      printf 'role,pid,starttime\n' > "$OUT/$name-processes.csv"
      "$LIVEKIT_BIN" --dev --config "$backup/livekit.yaml" --bind 127.0.0.1 > "$OUT/$name-livekit.log" 2>&1 &
      sfu_pid=$!; remember_pid "$sfu_pid" sfu
      wait_for "$SFU" "$sfu_pid"
      (cd web && HOST=127.0.0.1 PORT=7997 ORIGIN="$SITE" exec node build/index.js) > "$OUT/$name-web.log" 2>&1 &
      web_pid=$!; remember_pid "$web_pid" web
      wait_for "$SITE" "$web_pid"
      prove_listeners ready
      rc=0
      (cd web && SHARE_HEIGHT="$height" SHARE_FPS=60 SHARE_WORKLOAD="$workload" EXPECT_FULL_CONTROL=1 SECONDS="${SECONDS_PER_TEST:-24}" node tests/share-perf.ts) > "$OUT/$name.jsonl" 2> "$OUT/$name.stderr" || rc=$?
      echo "$rc" > "$OUT/$name.exit"
      prove_listeners after-media
      stop_trial
      printf 'passed\n' > "$OUT/$name.isolation"
      if [ "$rc" -ne 0 ]; then status=1; fi
    done
  done
done
restore
python3 web/tests/share-resolution-summary.py "$OUT" | tee "$OUT/summary.jsonl"
# A successful transport gate alone isn't evidence of 55fps at 1080p. Explicit final gate.
python3 web/tests/share-resolution-summary.py "$OUT" --require-1080 "${REPS:-2}" || status=1
exit "$status"
