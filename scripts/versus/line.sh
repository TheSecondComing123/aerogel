#!/usr/bin/env bash
# Makes the line of one running app bad, for calls that don't go through relay.mjs. Everything else keeps its own.
# sudo ./line.sh <pid> <seconds> [bw 250Kbit/s] [plr 0.1] [delay 100]
# It is good again afterwards, also after ctrl-c, and says so once it has looked.
set -euo pipefail
pid=$1 seconds=$2; shift 2
[ "$(id -u)" = 0 ] || { echo "needs sudo"; exit 1; }
# Only what the app and its helpers have open. A call that moves to another port needs this again.
all=$pid; for child in $(pgrep -P "$pid" || true); do all+=",$child"; done
ports=$(lsof -nP -a -p "$all" -iUDP -Fn | sed -nE 's/->.*//; s/^n.*:([0-9]+)$/\1/p' | sort -un | paste -sd, -)
[ -n "$ports" ] || { echo "no call found in $pid"; exit 1; }
token=
good() {
	trap - EXIT INT TERM
	pfctl -q -a com.apple/versus -F all 2>/dev/null || true
	dnctl -q delete 7801 2>/dev/null || true
	dnctl -q delete 7802 2>/dev/null || true
	[ -z "$token" ] || pfctl -q -X "$token" 2>/dev/null || true
	if [ -z "$(pfctl -a com.apple/versus -s dummynet 2>/dev/null)$(dnctl list 2>/dev/null | grep -E '^0*780[12]:')" ]; then echo "the line is good again"; else echo "STILL BAD: sudo pfctl -a com.apple/versus -F all; sudo dnctl -q flush"; exit 1; fi
}
trap good EXIT; trap 'exit 1' INT TERM
dnctl pipe 7801 config "$@"
dnctl pipe 7802 config "$@"
pfctl -q -a com.apple/versus -f - <<-RULES
	dummynet out quick proto udp from any port { $ports } to any pipe 7801
	dummynet in quick proto udp from any to any port { $ports } pipe 7802
RULES
token=$(pfctl -E 2>&1 | sed -n 's/^Token : //p')
echo "bad for $seconds s: $* on ports $ports"
sleep "$seconds"
