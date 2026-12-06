#!/bin/bash
# Hyprland check for the GPUI spike. Not run yet. Start the spike first, then run this for the
# length of the test: it prints the focused window and the layer surfaces once a second, and
# ends with the spike's CPU and memory. Usage: tools/hypr-watch.sh [seconds]
set -uo pipefail
seconds="${1:-40}"
pid=$(pgrep -x gpui-windows) || { echo "the spike is not running"; exit 1; }
ticks0=$(awk '{print $14 + $15}' /proc/"$pid"/stat)
for ((i = 0; i < seconds; i++)); do
  focus=$(hyprctl activewindow -j | jq -r '"\(.class) \(.title)"')
  layers=$(hyprctl layers -j | jq -r '[to_entries[] | .value.levels | to_entries[] | .key as $level | .value[] | select(.namespace | startswith("berang")) | "\(.namespace)@level\($level)"] | join(" ")')
  printf '%s  focused: %s  layers: %s\n' "$(date +%T)" "$focus" "$layers"
  sleep 1
done
ticks1=$(awk '{print $14 + $15}' /proc/"$pid"/stat)
hz=$(getconf CLK_TCK)
awk -v a="$ticks0" -v b="$ticks1" -v hz="$hz" -v s="$seconds" -v rss="$(awk '/VmRSS/ {print $2}' /proc/"$pid"/status)" \
  'BEGIN { printf "spike CPU %.2f%% of one core over %d s; RSS %d MB\n", 100 * (b - a) / hz / s, s, rss / 1024 }'
