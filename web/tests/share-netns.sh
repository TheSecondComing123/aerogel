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
cleanup() {
  set +e
  for pid in "${PIDS[@]}"; do kill "$pid" 2>/dev/null; done
  for pid in $(sudo -n ip netns pids "$NS" 2>/dev/null); do sudo -n kill "$pid" 2>/dev/null; done
  sudo -n ip netns del "$NS" 2>/dev/null
  sudo -n ip link del "$MH" 2>/dev/null
  sudo -n ip link del "$CH" 2>/dev/null
  rm -rf "$TMP"
}
trap cleanup EXIT
sudo -n true
for cmd in ip tc iptables socat curl sysctl; do command -v "$cmd" >/dev/null; done
# Refuse to replace existing addresses/interfaces or routes on an ordinary host.
if ip -o addr show | grep -Eq '198\.18\.[01]\.[12]/'; then echo 'Benchmark addresses already in use' >&2; exit 1; fi
sudo -n ip netns add "$NS"
for spec in "$MH $MS 198.18.0" "$CH $CS 198.18.1"; do
  read -r h s base <<<"$spec"
  sudo -n ip link add "$h" type veth peer name "$s"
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
  PIDS+=("$!")
}
start_slow control
sudo -n ip netns exec "$NS" socat TCP-LISTEN:9223,bind=198.18.1.2,reuseaddr,fork TCP:127.0.0.1:9222 >"$OUT/cdp-proxy.log" 2>&1 &
PIDS+=("$!")
# Bind signaling/web to the private veth host address only. ICE advertises that address.
# Preserve the repository codec whitelist, and use unique benchmark ports.
{ printf 'port: 7890\n'; sed 's/node_ip: 127\.0\.0\.1/node_ip: 198.18.0.1\n  tcp_port: 7891\n  udp_port: 7892\n  use_external_ip: false/' ../dev/livekit.yaml; } >"$TMP/livekit.yaml"
"$LIVEKIT_BIN" --dev --config "$TMP/livekit.yaml" --bind 198.18.0.1 --node-ip 198.18.0.1 >"$OUT/livekit.log" 2>&1 &
PIDS+=("$!")
# No unbundled Vite dev modules on a 1.2 Mbps cold join. Build and run the production adapter,
# with the same isolated endpoint at build and runtime. Keep the listener on the private media veth.
export LIVEKIT_URL=ws://198.18.0.1:7890 LIVEKIT_API_KEY=devkey LIVEKIT_API_SECRET=secret
pnpm build >"$OUT/web-build.log" 2>&1
HOST=198.18.0.1 PORT=5190 ORIGIN="$SITE" node build/index.js >"$OUT/web.log" 2>&1 &
PIDS+=("$!")
for url in "$SLOW_CDP/json/version" "http://198.18.0.1:7890" "$SITE"; do
  for i in $(seq 1 45); do if curl -s --max-time 2 "$url" >/dev/null; then break; fi; sleep 1; done
  curl -sS --max-time 3 "$url" >/dev/null
done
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
