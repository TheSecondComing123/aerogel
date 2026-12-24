#!/usr/bin/env bash
# Run on a disposable Linux test host with passwordless sudo, iproute2 and socat.
# Real SFU and media stay on two reserved benchmark veths. No production or Internet room.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${LIVEKIT_BIN:?Set LIVEKIT_BIN to verified local livekit-server 1.14.1}"
CHROME_BIN=${CHROME_BIN:-$(command -v google-chrome)}
: "${CHROME_BIN:?Set CHROME_BIN to real Chrome executable}"
OUT=${OUT:-$(mktemp -d /tmp/aerogel-share-results.XXXXXX)}
mkdir -p "$OUT"
OUT=$(realpath "$OUT")
TMP=$(mktemp -d /tmp/aerogel-netns.XXXXXX)
NS="aeroshare-$$"; MH="asmh$$"; MS="asms$$"; CH="asch$$"; CS="ascs$$"
PIDS=()
LINKS=()
NS_CREATED=0
declare -A START_TIMES=()
# /proc stat field 22 is the kernel process start time. Check it before each signal
# so a reused PID cannot target a process we did not start.
start_time() {
  local stat tail
  IFS= read -r stat < "/proc/$1/stat" || return 1
  tail=${stat##*) }
  local -a fields
  read -ra fields <<< "$tail"
  [[ ${fields[0]:-Z} != Z ]] || return 1
  printf '%s' "${fields[19]:-}"
}
remember_pid() {
  local pid=$1 label=$2
  PIDS+=("$pid")
  START_TIMES[$pid]=$(start_time "$pid" 2>/dev/null) || START_TIMES[$pid]=''
  printf '%s pid=%s start=%s\n' "$label" "$pid" "${START_TIMES[$pid]}" >> "$OUT/processes.log"
}
owned_alive() {
  local pid=$1 actual
  [[ -n ${START_TIMES[$pid]:-} ]] || return 1
  actual=$(start_time "$pid" 2>/dev/null) || return 1
  [[ "$actual" == "${START_TIMES[$pid]}" ]]
}
listeners() {
  sudo -n ss -H -lntup '( sport = :5190 or sport = :7890 or sport = :7891 or sport = :7892 )'
}
require_listener() {
  local snapshot=$1 transport=$2 port=$3 pid=$4
  if ! awk -v p="$port" -v proto="$transport" -v owner="pid=$pid," '$1 == proto && $5 ~ ":" p "$" && index($0, owner) { found=1 } END { exit !found }' <<< "$snapshot"; then
    echo "Expected $transport listener $port owned by launched PID $pid; refusing stale-server measurement" >&2
    return 1
  fi
}
namespace_pids() {
  if ((NS_CREATED)); then sudo -n ip netns pids "$NS" 2>/dev/null; fi
}
cleanup() {
  local status=$? failure=0 pid remaining snapshot
  trap - EXIT
  set +e
  {
    echo 'Stopping benchmark-owned processes and isolated namespace'
    for pid in "${PIDS[@]}"; do if owned_alive "$pid"; then kill -TERM "$pid" 2>/dev/null; fi; done
    # Every process in this namespace belongs to this freshly created benchmark namespace.
    for pid in $(namespace_pids); do sudo -n kill -TERM "$pid" 2>/dev/null; done
    # LiveKit handles TERM asynchronously. Wait before discarding the veth or starting the next variant.
    for _ in $(seq 1 25); do
      remaining=$(namespace_pids)
      for pid in "${PIDS[@]}"; do if owned_alive "$pid"; then remaining+=" $pid"; fi; done
      [[ -n ${remaining//[[:space:]]/} ]] || break
      sleep 0.2
    done
    for pid in "${PIDS[@]}"; do if owned_alive "$pid"; then echo "Escalating owned PID $pid after TERM grace"; kill -KILL "$pid" 2>/dev/null; fi; done
    for pid in $(namespace_pids); do sudo -n kill -KILL "$pid" 2>/dev/null; done
    for _ in $(seq 1 10); do
      remaining=$(namespace_pids)
      for pid in "${PIDS[@]}"; do if owned_alive "$pid"; then remaining+=" $pid"; fi; done
      [[ -n ${remaining//[[:space:]]/} ]] || break
      sleep 0.2
    done
    # Reap only launched children; do not wait forever for a still-running process.
    for pid in "${PIDS[@]}"; do
      if owned_alive "$pid"; then echo "Owned PID $pid remained alive"; failure=1; else wait "$pid" 2>/dev/null; fi
    done
    if [[ -n $(namespace_pids) ]]; then echo 'Benchmark namespace retained live processes'; failure=1; fi
    if ((NS_CREATED)); then sudo -n ip netns del "$NS" || failure=1; fi
    for name in "${LINKS[@]}"; do
      if ip link show "$name" >/dev/null 2>&1; then sudo -n ip link del "$name" || failure=1; fi
    done
    if ! snapshot=$(listeners); then echo 'Could not verify listener cleanup'; failure=1
    elif [[ -n "$snapshot" ]]; then echo 'Reserved ports remain occupied; no unrelated processes were killed:'; printf '%s\n' "$snapshot"; failure=1; fi
    if ip -o addr show | grep -Eq '198\.18\.[01]\.[12]/'; then echo 'Reserved benchmark addresses remain in use'; failure=1; fi
    rm -rf "$TMP"
    if ((failure)); then echo failed > "$OUT/cleanup-status.txt"; else echo passed > "$OUT/cleanup-status.txt"; fi
  } >> "$OUT/cleanup.log" 2>&1
  if ((failure)); then exit 1; fi
  exit "$status"
}
trap cleanup EXIT
sudo -n true
for cmd in ip tc iptables socat curl sysctl ss; do command -v "$cmd" >/dev/null; done
# Refuse to replace existing addresses/interfaces or routes on an ordinary host.
if ip -o addr show | grep -Eq '198\.18\.[01]\.[12]/'; then echo 'Benchmark addresses already in use' >&2; exit 1; fi
snapshot=$(listeners)
printf '%s\n' "$snapshot" > "$OUT/listeners-before.log"
if [[ -n "$snapshot" ]]; then echo 'Reserved benchmark ports already occupied; refusing to launch' >&2; exit 1; fi
sudo -n ip netns add "$NS"
NS_CREATED=1
for spec in "$MH $MS 198.18.0" "$CH $CS 198.18.1"; do
  read -r h s base <<<"$spec"
  sudo -n ip link add "$h" type veth peer name "$s"
  LINKS+=("$h")
  sudo -n ip link set "$s" netns "$NS"
  sudo -n ip addr add "$base.1/30" dev "$h"
  sudo -n ip link set "$h" up
  sudo -n ip netns exec "$NS" ip addr add "$base.2/30" dev "$s"
  sudo -n ip netns exec "$NS" ip link set "$s" up
done
sudo -n ip netns exec "$NS" ip link set lo up
# Ensure ICE cannot bypass the media qdisc via the CDP control interface.
sudo -n ip netns exec "$NS" sysctl -qw "net.ipv6.conf.$CS.disable_ipv6=1"
sudo -n ip netns exec "$NS" iptables -A INPUT -i "$CS" -p tcp --dport 9223 -j ACCEPT
sudo -n ip netns exec "$NS" iptables -A INPUT -i "$CS" -j DROP
sudo -n ip netns exec "$NS" iptables -A OUTPUT -o "$CS" -p tcp --sport 9223 -j ACCEPT
sudo -n ip netns exec "$NS" iptables -A OUTPUT -o "$CS" -j DROP
# CDP control on its own link. Do not throttle debugging commands and call that a media problem.
SITE=http://198.18.0.1:5190
SLOW_CDP=http://198.18.1.2:9223
export SITE SLOW_CDP BENCHMARK_NETWORK=1 CHROME="$CHROME_BIN"
start_slow() {
  sudo -n ip netns exec "$NS" runuser -u "$(id -un)" -- "$CHROME_BIN" --headless=new --no-sandbox \
    --remote-debugging-port=9222 --user-data-dir="$TMP/chrome-$1" --no-first-run --no-default-browser-check \
    --use-fake-device-for-media-stream --use-fake-ui-for-media-stream --mute-audio \
    --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows \
    --unsafely-treat-insecure-origin-as-secure="$SITE" about:blank >"$OUT/slow-chrome-$1.log" 2>&1 &
  remember_pid "$!" "slow-chrome-$1"
}
start_slow control
sudo -n ip netns exec "$NS" socat TCP-LISTEN:9223,bind=198.18.1.2,reuseaddr,fork TCP:127.0.0.1:9222 >"$OUT/cdp-proxy.log" 2>&1 &
remember_pid "$!" cdp-proxy
# Bind signaling/web to the private veth host address only. ICE advertises that address.
# Preserve the repository codec whitelist, and use unique benchmark ports.
BWE_MODE=${SFU_BWE_MODE:-remote}
case "$BWE_MODE" in remote) send_bwe=false;; send) send_bwe=true;; *) echo "Unknown isolated SFU_BWE_MODE: $BWE_MODE" >&2; exit 1;; esac
# The only differing config is the official estimator choice. Do not disable congestion control,
# force a layer, change the bitrate, or override the upstream default pacer.
{ printf 'port: 7890\n'; sed 's/node_ip: 127\.0\.0\.1/node_ip: 198.18.0.1\n  tcp_port: 7891\n  udp_port: 7892\n  use_external_ip: false/' ../dev/livekit.yaml | \
  sed "/^  use_external_ip: false$/a\\  congestion_control:\n    enabled: true\n    use_send_side_bwe: $send_bwe"; } >"$TMP/livekit.yaml"
printf '%s\n' "$BWE_MODE" > "$OUT/bwe-mode.txt"
cp "$TMP/livekit.yaml" "$OUT/livekit-config.yaml"
"$LIVEKIT_BIN" --dev --config "$TMP/livekit.yaml" --bind 198.18.0.1 --node-ip 198.18.0.1 >"$OUT/livekit.log" 2>&1 &
sfu_pid=$!; remember_pid "$sfu_pid" livekit
# No unbundled Vite dev modules on a 1.2 Mbps cold join. Build and run the production adapter,
# with the same isolated endpoint at build and runtime. Keep the listener on the private media veth.
export LIVEKIT_URL=ws://198.18.0.1:7890 LIVEKIT_API_KEY=devkey LIVEKIT_API_SECRET=secret
pnpm build >"$OUT/web-build.log" 2>&1
HOST=198.18.0.1 PORT=5190 ORIGIN="$SITE" node build/index.js >"$OUT/web.log" 2>&1 &
web_pid=$!; remember_pid "$web_pid" web
for url in "$SLOW_CDP/json/version" "http://198.18.0.1:7890" "$SITE"; do
  for i in $(seq 1 45); do if curl -s --max-time 2 "$url" >/dev/null; then break; fi; sleep 1; done
  curl -sS --max-time 3 "$url" >/dev/null
done
snapshot=$(listeners)
printf '%s\n' "$snapshot" > "$OUT/listeners-ready.log"
owned_alive "$sfu_pid" && owned_alive "$web_pid" || { echo 'Launched benchmark server exited before readiness' >&2; exit 1; }
require_listener "$snapshot" tcp 7890 "$sfu_pid"
require_listener "$snapshot" tcp 7891 "$sfu_pid"
require_listener "$snapshot" udp 7892 "$sfu_pid"
require_listener "$snapshot" tcp 5190 "$web_pid"
# Every workload has its own matched clean/shaped/recovered run and evidence files.
# A failed stress run is still a real result; continue to the other workloads and return failure at the end.
export EXPECT_SIMULCAST=1
status=0
seed=()
mode=unseeded
if [[ -n "${NETEM_SEED:-}" ]]; then
  [[ "$NETEM_SEED" =~ ^[0-9]+$ ]]
  # Test capability on our disposable veth before either control or shaped measurements.
  if sudo -n tc qdisc replace dev "$MH" root netem rate 1000kbit delay 1ms loss 1% limit 50 seed "$NETEM_SEED" >"$OUT/netem-seed-probe.log" 2>&1 && \
    sudo -n tc qdisc show dev "$MH" | tee -a "$OUT/netem-seed-probe.log" | grep -qE "(^| )seed $NETEM_SEED( |$)"; then
    seed=(seed "$NETEM_SEED"); mode="seeded:$NETEM_SEED"
  else
    echo 'Pinned netem seed not supported or not observable; using explicitly logged unseeded configuration.' | tee -a "$OUT/netem-seed-probe.log" >&2
    sudo -n tc qdisc replace dev "$MH" root netem rate 1000kbit delay 1ms loss 1% limit 50 >>"$OUT/netem-seed-probe.log" 2>&1
  fi
  sudo -n tc qdisc del dev "$MH" root
fi
printf '%s\n' "$mode" > "$OUT/netem-mode.txt"
# Optional explicit cases: each fixes workload:cap_kbps:delay_ms:loss_percent before measurement.
# Legacy SHARE_WORKLOADS/CAP_KBPS/DELAY_MS/LOSS_PERCENT are still supported.
explicit=${SHARE_CASES:-}
if [[ -n "$explicit" ]]; then cases=$explicit; else
  cases=''
  for workload in ${SHARE_WORKLOADS:-scroll mixed stress}; do
    cases+=" $workload:${CAP_KBPS:-1200}:${DELAY_MS:-60}:${LOSS_PERCENT:-1}"
  done
fi
ensure_slow() {
  if ! curl -fsS --max-time 2 "$SLOW_CDP/json/version" >/dev/null; then
    start_slow "$1"
    for i in $(seq 1 30); do if curl -fsS --max-time 2 "$SLOW_CDP/json/version" >/dev/null 2>&1; then break; fi; sleep 1; done
    curl -fsS --max-time 2 "$SLOW_CDP/json/version" >/dev/null
  fi
}
{ ip -o addr show dev "$MH"; ip -o addr show dev "$CH"; sudo -n ip netns exec "$NS" ip -o addr; sudo -n ip netns exec "$NS" iptables -S; } >"$OUT/network-isolation.log"
printf '#!/bin/bash\nset -e\nsudo -n tc -s qdisc show dev %q\nsudo -n tc qdisc del dev %q root\nsudo -n tc -s qdisc show dev %q\n' "$MH" "$MH" "$MH" >"$TMP/recover"
chmod +x "$TMP/recover"
for spec in $cases; do
  IFS=: read -r workload CAP DELAY LOSS extra <<< "$spec"
  case "$workload" in scroll|mixed|stress|coherent) ;; *) echo "unknown workload $workload" >&2; exit 1;; esac
  [[ -z "$extra" && "$CAP" =~ ^[0-9]+$ && "$DELAY" =~ ^[0-9]+$ && "$LOSS" =~ ^[0-9]+([.][0-9]+)?$ ]]
  # Include predefined conditions in filenames so a repeated workload at another cap cannot overwrite evidence.
  tag=$workload
  if [[ -n "$explicit" ]]; then tag="$workload-$CAP-$DELAY-$LOSS"; fi
  printf 'Case %s: cap=%s kbps delay=%s ms loss=%s%%\n' "$workload" "$CAP" "$DELAY" "$LOSS"
  ensure_slow "control-$tag"
  evidence=''; if [[ "${STARTUP_EVIDENCE:-0}" == 1 ]]; then evidence="$OUT/frames/control-$tag"; fi
  run_status=0
  STARTUP_EVIDENCE_DIR="$evidence" SHARE_WORKLOAD="$workload" EXPECT_FULL_CONTROL=1 RECOVERY_SECONDS=0 SECONDS=${CONTROL_SECONDS:-24} \
    node tests/share-perf.ts >"$OUT/control-$tag.jsonl" 2>"$OUT/control-$tag.stderr" || run_status=$?
  echo "$run_status" > "$OUT/control-$tag.exit"
  if ((run_status)); then status=1; fi
  ensure_slow "shaped-$tag"
  sudo -n tc qdisc replace dev "$MH" root netem rate "${CAP}kbit" delay "${DELAY}ms" loss "${LOSS}%" limit 50 "${seed[@]}"
  sudo -n tc -s qdisc show dev "$MH" >"$OUT/tc-before-$tag.log"
  evidence=''; if [[ "${STARTUP_EVIDENCE:-0}" == 1 ]]; then evidence="$OUT/frames/shaped-$tag"; fi
  run_status=0
  STARTUP_EVIDENCE_DIR="$evidence" SHARE_WORKLOAD="$workload" EXTERNAL_SHAPER=1 RECOVERY_HOOK="$TMP/recover" SLOW_KBPS="$CAP" SLOW_DELAY="$DELAY" SLOW_LOSS="$LOSS" \
    SECONDS=${SHAPED_SECONDS:-30} RECOVERY_SECONDS=${RECOVERY_SECONDS:-24} \
    node tests/share-perf.ts >"$OUT/shaped-$tag.jsonl" 2>"$OUT/shaped-$tag.stderr" || run_status=$?
  echo "$run_status" > "$OUT/shaped-$tag.exit"
  if ((run_status)); then status=1; fi
  sudo -n tc -s qdisc show dev "$MH" >"$OUT/tc-after-$tag.log"
  # If first picture/join failed before recovery, remove this workload's temporary cap before control.
  if sudo -n tc qdisc show dev "$MH" | grep -q '^qdisc netem '; then sudo -n tc qdisc del dev "$MH" root; fi
done
printf 'Raw benchmark logs: %s\n' "$OUT"
exit "$status"
