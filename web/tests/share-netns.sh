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
LIVEKIT_URL=ws://198.18.0.1:7890 LIVEKIT_API_KEY=devkey LIVEKIT_API_SECRET=secret \
  pnpm dev --host 198.18.0.1 --port 5190 --strictPort >"$OUT/web.log" 2>&1 &
PIDS+=("$!")
for url in "$SLOW_CDP/json/version" "http://198.18.0.1:7890" "$SITE"; do
  for i in $(seq 1 45); do if curl -s --max-time 2 "$url" >/dev/null; then break; fi; sleep 1; done
  curl -sS --max-time 3 "$url" >/dev/null
done
# The harness closes its contexts after each run. Restart the debugger if needed.
# Baseline and weak run use identical synthetic stress content and controller/receiver placement.
export SHARE_WORKLOAD=${SHARE_WORKLOAD:-stress}
export EXPECT_SIMULCAST=1
status=0
EXPECT_FULL_CONTROL=1 SECONDS=${CONTROL_SECONDS:-24} node tests/share-perf.ts >"$OUT/control.jsonl" 2>"$OUT/control.stderr" || status=1
# Reconnect to a fresh external browser if this CDP implementation closed it.
if ! curl -fsS --max-time 2 "$SLOW_CDP/json/version" >/dev/null; then
  start_slow shaped
  for i in $(seq 1 30); do if curl -fsS --max-time 2 "$SLOW_CDP/json/version" >/dev/null 2>&1; then break; fi; sleep 1; done
  curl -fsS --max-time 2 "$SLOW_CDP/json/version" >/dev/null
fi
CAP=${CAP_KBPS:-1200}; DELAY=${DELAY_MS:-60}; LOSS=${LOSS_PERCENT:-1}
[[ "$CAP" =~ ^[0-9]+$ && "$DELAY" =~ ^[0-9]+$ && "$LOSS" =~ ^[0-9]+$ ]]
sudo -n tc qdisc replace dev "$MH" root netem rate "${CAP}kbit" delay "${DELAY}ms" loss "${LOSS}%" limit 50
{ ip -o addr show dev "$MH"; ip -o addr show dev "$CH"; sudo -n ip netns exec "$NS" ip -o addr; sudo -n ip netns exec "$NS" iptables -S; } >"$OUT/network-isolation.log"
sudo -n tc -s qdisc show dev "$MH" >"$OUT/tc-before.log"
printf '#!/bin/bash\nset -e\nsudo -n tc -s qdisc show dev %q\nsudo -n tc qdisc del dev %q root\nsudo -n tc -s qdisc show dev %q\n' "$MH" "$MH" "$MH" >"$TMP/recover"
chmod +x "$TMP/recover"
EXTERNAL_SHAPER=1 RECOVERY_HOOK="$TMP/recover" SLOW_KBPS="$CAP" SLOW_DELAY="$DELAY" SLOW_LOSS="$LOSS" \
 SECONDS=${SHAPED_SECONDS:-30} RECOVERY_SECONDS=${RECOVERY_SECONDS:-24} node tests/share-perf.ts >"$OUT/shaped.jsonl" 2>"$OUT/shaped.stderr" || status=1
sudo -n tc -s qdisc show dev "$MH" >"$OUT/tc-after.log"
printf 'Raw benchmark logs: %s\n' "$OUT"
exit "$status"
