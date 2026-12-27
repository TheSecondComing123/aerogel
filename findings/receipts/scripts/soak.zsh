# Verbatim wait_for and the pass test from scripts/soak.sh, on the log of a client that never notices the fault.
wait_for() {
  for _ in $(seq $(( $3 * 2 ))); do grep -q "$2" $1 && return; sleep 0.5; done
}
log=$(mktemp "${TMPDIR:-/tmp}/soak.XXXXXX"); print 'state Connecting\nstate Connected' > $log
for scenario in 0 2; do
  case $scenario in
    0) name=restart; want="state Connected"; wait_for $log "Reconnecting" 1 ;;
    2) name=freeze; want="state Connected"; wait_for $log "Reconnecting" 1 ;;
  esac
  last=$(grep "^state" $log | tail -1)
  if [[ $last == $want ]]; then ok=ok; else ok=FAIL; fi
  echo "$name, never reconnected: $ok"
done
