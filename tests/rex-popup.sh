#!/usr/bin/env bash
# End-to-end on a running Rex server. Run after cargo build; no installed
# action, Remote Control, change of app focus, or user state file required.
# PADDOCK_TIMINGS=1 also times launch to first filtered card and an isolated
# OSC 7501 permission request to visible card, using the local monotonic clock.
set -eu
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
BIN=${PADDOCK_TEST_BIN:-$ROOT/target/debug/paddock}
command -v rex >/dev/null && rex --autostart=false whoami >/dev/null 2>&1 || { echo 'skip: no running Rex server'; exit 0; }
for tool in jq perl; do command -v "$tool" >/dev/null || { echo "missing test dependency: $tool" >&2; exit 1; }; done
[ -x "$BIN" ] || { echo 'build paddock first: cargo build' >&2; exit 1; }
TMP=$(mktemp -d "${TMPDIR:-/tmp}/paddock-rex-popup.XXXXXX")
SESSION=''
timings=${PADDOCK_TIMINGS:-0}
interval=0.1
[ "$timings" != 1 ] || interval=0.01
now_ms() { perl -MTime::HiRes=clock_gettime,CLOCK_MONOTONIC -e 'print int(1000*clock_gettime(CLOCK_MONOTONIC))'; }
cleanup() {
  [ -z "$SESSION" ] || rex kill "$SESSION" >/dev/null 2>&1
  rm -rf "$TMP"
}
trap cleanup EXIT
# A program, not the picker, owns these records. The marker lets us replace
# the first report only after the actual picker has displayed it.
SESSION=$(rex new "paddock-popup-test-$$" --shell=none --json -- perl -MTime::HiRes=clock_gettime,CLOCK_MONOTONIC -e '
  $|=1; print "\e]2;Popup fallback\a\e]7501;app=paddocktest:state=blocked:title=UG9wdXAgdGFzaw==:progress=42:msg=QXBwcm92ZT8=\a";
  until (-e $ARGV[0]) { select undef, undef, undef, 0.1 }
  print "\e]7501;app=paddocktest:state=working:msg=UmVhZGluZw==\a";
  until (-e $ARGV[1]) { select undef, undef, undef, 0.01 }
  my $at = int(1000*clock_gettime(CLOCK_MONOTONIC));
  print "\e]7501;app=paddocktest:state=blocked:kind=permission:msg=UmV0cnkgZWRpdD8=\a";
  open(my $f, ">", $ARGV[2]) or die; print $f "$at\n"; close $f; sleep 60;
' "$TMP/replace" "$TMP/ask" "$TMP/reported" | jq -er .session_id)
if [ "$timings" = 1 ]; then launch=$(now_ms); fi
BLOCK=$(rex run -s "$SESSION" --focus=false --shell=none --json -- env -u REX_SESSION -u TMUX XDG_STATE_HOME="$TMP" XDG_CACHE_HOME="$TMP/cache" "$BIN" --tab agents | jq -er '.block_ids[0]')
wait_for() {
  local n screen
  for ((n=0; n<100; n++)); do
    screen=$(rex capture -s "$SESSION" -b "$BLOCK" --trim) || return 1
    if [[ $screen == *"$1"* && $screen == *"$2"* && $screen != *"$3"* ]]; then return 0; fi
    sleep "$interval"
  done
  echo "picker did not display '$1' and '$2' without '$3'" >&2
  return 1
}
# Filter the picker so unrelated agents cannot push the test card off screen.
# Only send input to the disposable picker, once it is in its TUI.
for ((i=0; i<100; i++)); do
  if rex block call -s "$SESSION" -b "$BLOCK" modes | jq -e '.screen == "alternate"' >/dev/null; then break; fi
  sleep "$interval"
done
[ "$i" -lt 100 ] || { echo 'picker did not open' >&2; exit 1; }
rex send -s "$SESSION" -b "$BLOCK" paddocktest >/dev/null
wait_for 'Popup task' '42% · Approve?' 'Popup fallback'
if [ "$timings" = 1 ]; then opened=$(( $(now_ms) - launch )); fi
touch "$TMP/replace"
wait_for 'Popup fallback' 'Reading' '42% · Approve?'
if [ "$timings" = 1 ]; then
  sleep 1 # measure a status transition, not the throttle after initial load
  touch "$TMP/ask"
  wait_for 'Popup fallback' 'Retry edit?' 'Reading'
  latency=$(( $(now_ms) - $(<"$TMP/reported") ))
  echo "launch_to_filtered_card_ms=$opened blocked_to_card_ms=$latency"
fi
echo 'ok   bare paddock with REX_BLOCK: live task title and progress, then terminal fallback and replacement note'
