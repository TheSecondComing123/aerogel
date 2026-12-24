#!/usr/bin/env bash
# Disposable Linux CI runner only; real UDP through one private shaped veth and separate CDP control.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${LIVEKIT_BIN:?Set LIVEKIT_BIN to verified local livekit-server 1.14.1}"
: "${OUT:?Set OUT to a new directory for this revision/run}"
CHROME_BIN=${CHROME_BIN:-$(command -v google-chrome)}
CAP=${CAP:-200}; DELAY=${DELAY:-50}; JITTER=${JITTER:-20}; LOSS=${LOSS:-5}; SEED=${SEED:-none}
[[ "$CAP" =~ ^[0-9]+$ && "$DELAY" =~ ^[0-9]+$ && "$JITTER" =~ ^[0-9]+$ && "$LOSS" =~ ^[0-9]+([.][0-9]+)?$ && ( "$SEED" == none || "$SEED" =~ ^[0-9]+$ ) ]]
mkdir -p "$OUT"; OUT=$(realpath "$OUT")
[[ -z $(ls -A "$OUT") ]] || { echo "Output directory is not empty; refusing stale evidence" >&2; exit 1; }
TMP=$(mktemp -d); NS="audio-$$"; MH="aumh$$"; MS="aums$$"; CH="auch$$"; CS="aucs$$"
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
sudo -n ip netns exec "$NS" sysctl -qw "net.ipv6.conf.$CS.disable_ipv6=1"
# No media, signalling, or alternate ICE route through the unshaped debugging interface.
sudo -n ip netns exec "$NS" iptables -A INPUT -i "$CS" -p tcp --dport 9223 -j ACCEPT
sudo -n ip netns exec "$NS" iptables -A INPUT -i "$CS" -j DROP
sudo -n ip netns exec "$NS" iptables -A OUTPUT -o "$CS" -p tcp --sport 9223 -j ACCEPT
sudo -n ip netns exec "$NS" iptables -A OUTPUT -o "$CS" -j DROP
export SITE=http://198.18.0.1:5190 SFU=http://198.18.0.1:7890 SLOW_CDP=http://198.18.1.2:9223 CHROME="$CHROME_BIN"
export BENCHMARK_NETWORK="udp-downlink-cap=${CAP}kbit-delay=${DELAY}ms-jitter=${JITTER}ms-loss=${LOSS}%-seed=$SEED"
sudo -n ip netns exec "$NS" runuser -u "$(id -un)" -- "$CHROME_BIN" --headless=new --no-sandbox \
	--remote-debugging-port=9222 --user-data-dir="$TMP/chrome" --no-first-run --no-default-browser-check \
	--use-fake-device-for-media-stream --use-fake-ui-for-media-stream --mute-audio \
	--disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows \
	--unsafely-treat-insecure-origin-as-secure="$SITE" about:blank >"$OUT/chrome.log" 2>&1 &
remember_pid "$!" slow-chrome
sudo -n ip netns exec "$NS" socat TCP-LISTEN:9223,bind=198.18.1.2,reuseaddr,fork TCP:127.0.0.1:9222 >"$OUT/cdp.log" 2>&1 &
remember_pid "$!" cdp-proxy
{ printf 'port: 7890\n'; sed 's/node_ip: 127\.0\.0\.1/node_ip: 198.18.0.1\n  tcp_port: 7891\n  udp_port: 7892\n  use_external_ip: false/' ../dev/livekit.yaml; } >"$TMP/livekit.yaml"
"$LIVEKIT_BIN" --dev --config "$TMP/livekit.yaml" --bind 198.18.0.1 --node-ip 198.18.0.1 >"$OUT/livekit.log" 2>&1 &
sfu_pid=$!; remember_pid "$sfu_pid" livekit
export LIVEKIT_URL=ws://198.18.0.1:7890 LIVEKIT_API_KEY=devkey LIVEKIT_API_SECRET=secret
pnpm build >"$OUT/build.log" 2>&1
HOST=198.18.0.1 PORT=5190 ORIGIN="$SITE" node build/index.js >"$OUT/web.log" 2>&1 &
web_pid=$!; remember_pid "$web_pid" web
cp "$TMP/livekit.yaml" "$OUT/livekit-config.yaml"
for url in "$SLOW_CDP/json/version" "$SFU" "$SITE"; do
	for i in $(seq 1 45); do if curl -s --max-time 2 "$url" >/dev/null; then break; fi; sleep 1; done
	curl -sS --max-time 3 "$url" >/dev/null
done
verify_servers() {
  local snapshot
  snapshot=$(listeners)
  printf '%s\n' "$snapshot"
  owned_alive "$sfu_pid" && owned_alive "$web_pid" || { echo 'Launched benchmark server exited' >&2; return 1; }
  require_listener "$snapshot" tcp 7890 "$sfu_pid"
  require_listener "$snapshot" tcp 7891 "$sfu_pid"
  require_listener "$snapshot" udp 7892 "$sfu_pid"
  require_listener "$snapshot" tcp 5190 "$web_pid"
}
verify_servers > "$OUT/listeners-ready.log"
{ ip -o addr show dev "$MH"; ip -o addr show dev "$CH"; sudo -n ip netns exec "$NS" ip -o addr; sudo -n ip netns exec "$NS" iptables -S; } >"$OUT/network.log"
{
	printf '#!/bin/bash\nset -e\nsudo -n tc qdisc replace dev %q root netem limit 100 delay %q %q loss random %q rate %q' "$MH" "${DELAY}ms" "${JITTER}ms" "${LOSS}%" "${CAP}kbit"
	if [[ "$SEED" != none ]]; then printf ' seed %q' "$SEED"; fi
	printf '\nsudo -n tc -s qdisc show dev %q > %q\n' "$MH" "$OUT/qdisc-start.log"
} >"$TMP/shape"
printf '#!/bin/bash\nset -e\nsudo -n tc -s qdisc show dev %q > %q\nsudo -n tc qdisc del dev %q root\n' "$MH" "$OUT/qdisc-end.log" "$MH" >"$TMP/recover"
chmod +x "$TMP/shape" "$TMP/recover"
SHAPE_HOOK="$TMP/shape" RECOVERY_HOOK="$TMP/recover" node tests/audio-perf.ts >"$OUT/samples.jsonl" 2>"$OUT/samples.stderr"
verify_servers > "$OUT/listeners-finished.log"
