#!/bin/zsh
# Phase 2 exit test, unattended: cycles server restart, server stop and a 60 s freeze of the
# client, with two guests in the room, and checks each run ends where it should.
#   scripts/soak.sh [runs]
# Needs the dev server running as a container named $CONTAINER, not started with --rm.
set -u
cd "${0:A:h}/.."
CONTAINER=${CONTAINER:-aerogel-livekit}
RUNS=${1:-20}
cargo build -q --release -p call --examples || exit 1
BIN=target/release/examples
LOG=$(mktemp -d)
pass=0

# Waits until the log has a line matching $2, at most $3 seconds, and says whether it came.
wait_for() {
  for _ in $(seq $(( $3 * 2 ))); do grep -q "$2" $1 && return; sleep 0.5; done
  return 1
}

for run in $(seq $RUNS); do
  scenario=$(( (run - 1) % 3 ))
  room=soak-$run-$RANDOM
  log=$LOG/$run.log
  $BIN/guests 2 320 180 $room > /dev/null 2>&1 &
  guests=$!
  AEROGEL_NO_CAMERA=1 AEROGEL_TOKEN=$($BIN/token me $room) $BIN/headless > $log 2>/dev/null &
  client=$!
  wait_for $log "state Connected" 15
  sleep 2
  noticed=1
  case $scenario in
    0) name=restart; want="state Connected"
       docker restart $CONTAINER > /dev/null
       wait_for $log "Reconnecting" 10 || noticed=0; sleep 10 ;;
    1) name=stop; want="state Ended(ConnectionLost)"
       docker stop $CONTAINER > /dev/null
       wait_for $log "Ended" 150
       docker start $CONTAINER > /dev/null; sleep 3 ;;
    2) name=freeze; want="state Connected"
       kill -STOP $client; sleep 60; kill -CONT $client
       wait_for $log "Reconnecting" 10 || noticed=0; sleep 10 ;;
  esac
  last=$(grep "^state" $log | tail -1)
  if [[ $last == $want && $noticed == 1 ]]; then pass=$(( pass + 1 )); ok=ok; else ok=FAIL; fi
  echo "run $run $name: $ok ($(tr '\n' ' ' < $log))"
  kill $client $guests 2> /dev/null
  wait $client $guests 2> /dev/null
done
echo "$pass/$RUNS"
