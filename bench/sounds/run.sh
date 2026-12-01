#!/bin/bash
# Checks that Kitten says the words in cases.tsv as each case says, through Berang's own cleanup and phonemes.
# usage: bench/sounds/run.sh   Needs Kitten installed in Berang, which brings the lexicons.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/../../mac"
swift build -c release --product berang-say
bin="$(swift build -c release --show-bin-path)"

# MLX reads its compiled Metal shaders from beside the program, and swift build doesn't make them.
if [ ! -f "$bin/mlx.metallib" ]; then
  shaders="$(find /Applications/Berang.app -name default.metallib 2>/dev/null | head -1)"
  [ -n "$shaders" ] || { echo "No Metal shaders: install Berang, or copy its default.metallib to $bin/mlx.metallib." >&2; exit 1; }
  cp "$shaders" "$bin/mlx.metallib"
fi

"$bin/berang-say" sounds "$here/cases.tsv"
