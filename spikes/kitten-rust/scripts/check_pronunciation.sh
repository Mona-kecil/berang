#!/bin/bash
# Pronunciation check: scores bench/sounds/*.tsv with the Swift build and with this spike, and counts how many sentences
# of bench/corpus.json (and of the sounds files) get identical phonemes. Also compares both with Kitten's own training
# frontend, which is Python Misaki.
#
# usage: spikes/kitten-rust/scripts/check_pronunciation.sh <out-dir>
# env:   BERANG_BENCH  the checkout holding bench/, its Python env and models, and the Swift build
#                      (default: this checkout)
set -euo pipefail

here="$(cd "$(dirname "$0")/.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"
root="${BERANG_BENCH:-$here/../..}"
say="$root/mac/.xcbuild/Build/Products/Release/berang-say"
rust="$here/target/release/kitten-rust"
sounds="$root/bench/sounds"
site="$root/bench/envs/kitten2_nano/lib/python3.12/site-packages"
snapshot="$(echo "$root"/bench/models/kitten2_nano/hf/hub/models--KittenML--kitten-tts-2-nano/snapshots/*)"

python3 -I "$here/scripts/compare_phonemes.py" "$say" "$rust" "$out" \
  "$sounds/cases.tsv" "$sounds/held-out.tsv" "$sounds/fresh.tsv" "$root/bench/corpus.json" "$here/scripts/oov.tsv"

# berang-say loads MLX's shaders from beside itself.
cd "$(dirname "$say")"
for f in cases held-out fresh; do
  swift_score="$(./berang-say sounds "$sounds/$f.tsv" | tail -1)"
  rust_score="$("$rust" sounds --prepared "$out/prepared.json" "$sounds/$f.tsv" | tail -1)"
  echo "$f.tsv: swift $swift_score; rust $rust_score"
done

"$root/bench/envs/kitten2_nano/bin/python" -I "$here/scripts/reference_phonemes.py" "$site" "$snapshot" "$out" >/dev/null 2>&1
python3 -I "$here/scripts/three_way.py" "$out" "$root/bench"
