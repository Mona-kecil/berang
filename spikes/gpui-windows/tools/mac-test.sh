#!/bin/bash
# Mac live check for the GPUI spike. Needs Accessibility access for the terminal.
# It opens a throwaway TextEdit document, starts the spike behind it, and checks that the
# player and the highlight never take the keyboard from TextEdit. Keys go only into that
# document, and only while TextEdit is frontmost. SKIP_PERF=1 skips the 30 s CPU sample.
set -uo pipefail
cd "$(dirname "$0")/.."

app=target/BerangSpike.app
probe=target/probe
log=/tmp/gpui-spike.log
failed=0

check() { if [ "$2" = 0 ]; then echo "PASS  $1"; else echo "FAIL  $1"; failed=1; fi; }
doc() { osascript -e 'tell application "TextEdit" to get text of front document'; }
front() { $probe front | sed 's/frontmost: //'; }
count() { $probe windows BerangSpike | wc -l | tr -d ' '; }
field() { sed -n "s/.*$1=\([0-9-]*\).*/\1/p"; }
tray() { ($probe press "$pid" >/dev/null 2>&1 &); sleep 1.2; $probe press "$pid" "$1" >/dev/null; sleep 1; }

[ -f $probe ] || swiftc -O tools/probe.swift -o $probe
cargo build --quiet && ./mac-app.sh >/dev/null

body=""
for i in $(seq 1 40); do body+="Line $i the quick brown fox jumps over the lazy dog again and again.\n"; done
osascript -e "tell application \"TextEdit\" to make new document with properties {text:\"$body\"}" \
  -e 'tell application "TextEdit" to activate'
sleep 1.5
read -r tx ty < <($probe windows TextEdit | head -1 | { read -r l; echo "$(echo "$l" | field x) $(echo "$l" | field y)"; })
hx=$((tx + 120)); hy=$((ty + 180))

rm -f $log
open -g $app --args --show-after 5 --highlight $hx,$hy,300,40 --log $log
sleep 2
check "TextEdit stays frontmost while the highlight opens" $([ "$(front)" = TextEdit ] && echo 0 || echo 1)
check "only the highlight exists before --show-after" $([ "$(count)" = 1 ] && echo 0 || echo 1)
sleep 5
pid=$(pgrep -x gpui-windows)
check "the player appears after --show-after" $([ "$(count)" = 2 ] && echo 0 || echo 1)
check "TextEdit stays frontmost when the player appears" $([ "$(front)" = TextEdit ] && echo 0 || echo 1)

player=$($probe windows BerangSpike | rg 'w=64 h=200')
px=$(echo "$player" | field x); py=$(echo "$player" | field y)
check "the player is 64 x 200 at the right edge" $([ -n "$player" ] && [ $((px + 64)) -ge 1000 ] && echo 0 || echo 1)

$probe click $((px + 32)) $((py + 65)) >/dev/null; sleep 0.7
check "Play receives the click" $(rg -q 'play clicked' $log && echo 0 || echo 1)
check "TextEdit stays frontmost after Play" $([ "$(front)" = TextEdit ] && echo 0 || echo 1)
$probe type P >/dev/null; sleep 0.4
check "a key press after Play reaches the TextEdit document" $([ "$(doc | head -c1)" = P ] && echo 0 || echo 1)
check "the spike has no key window" $($probe keywin "$pid" | rg -q 'AXFocusedWindow: none' && echo 0 || echo 1)

$probe tree "$pid" >/dev/null; sleep 1
tree=$($probe tree "$pid")
check "AX tree shows a button named Play" $(echo "$tree" | rg -q 'AXButton title="(Play|Pause)"' && echo 0 || echo 1)
check "AX tree shows a button named Close" $(echo "$tree" | rg -q 'AXButton title="Close"' && echo 0 || echo 1)

$probe click $((hx + 150)) $((hy + 20)) >/dev/null; sleep 0.5
$probe type H >/dev/null; sleep 0.4
echo "      the H landed on $(doc | rg -n H | cut -c1-8 | tr '\n' ' ')"
check "a click inside the highlight lands in TextEdit" $(doc | rg -q H && ! doc | head -1 | rg -q H && echo 0 || echo 1)

$probe click $((px + 32)) $((py + 135)) >/dev/null; sleep 1
check "Close closes the player" $([ "$(count)" = 1 ] && echo 0 || echo 1)
check "the tray icon exists" $($probe extras "$pid" | rg -q 'tray item' && echo 0 || echo 1)
tray "Show player"
check "tray Show player reopens it" $([ "$(count)" = 2 ] && echo 0 || echo 1)
tray "Hide player"
check "tray Hide player closes it" $([ "$(count)" = 1 ] && echo 0 || echo 1)
tray "Hide highlight"
check "tray Hide highlight closes it" $([ "$(count)" = 0 ] && echo 0 || echo 1)
tray "Show highlight"
tray "Show player"
check "tray Show highlight and Show player reopen both" $([ "$(count)" = 2 ] && echo 0 || echo 1)
check "TextEdit is still frontmost after all tray actions" $([ "$(front)" = TextEdit ] && echo 0 || echo 1)

if [ -z "${SKIP_PERF:-}" ]; then
  sleep 3
  cpu=$(top -l 31 -s 1 -pid "$pid" -stats pid,cpu 2>/dev/null | rg "^$pid" | awk '{s+=$2; n++} END{printf "%.2f", s/n}')
  rss=$(ps -o rss= -p "$pid" | awk '{printf "%d", $1/1024}')
  echo "      idle CPU ${cpu}% over 30 s, RSS ${rss} MB"
  check "idle CPU under 1%" $(awk "BEGIN{print ($cpu < 1) ? 0 : 1}")
  check "memory under 80 MB" $([ "$rss" -lt 80 ] && echo 0 || echo 1)
fi

tray "Quit"
check "tray Quit ends the process" $(pgrep -x gpui-windows >/dev/null && echo 1 || echo 0)
osascript -e 'tell application "TextEdit" to close front document saving no' >/dev/null 2>&1
exit $failed
