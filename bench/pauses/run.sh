#!/bin/sh
# Scores the pauses Berang's voices leave at the boundaries in bench/pauses/cases.json.
# usage: bench/pauses/run.sh [-o DIR] [kitten] [phonon]   Both engines by default; Phonon is skipped when it isn't installed.
# Keeps the audio and results in DIR, a new temporary folder by default. Needs uv. The first run downloads the
# alignment model, about 360 MB. Kitten needs Berang installed, for its Metal shaders.
set -e
here=$(cd "$(dirname "$0")" && pwd)
out=
[ "$1" = "-o" ] && { out=$2; shift 2; }
out=${out:-$(mktemp -d)}
mkdir -p "$out"
out=$(cd "$out" && pwd)
engines=${*:-kitten phonon}

cd "$here/../../mac"
swift build -c release --product berang-say
bin=$(swift build -c release --show-bin-path)
if [ ! -f "$bin/mlx.metallib" ]; then
  shaders=$(find /Applications/Berang.app -name default.metallib 2>/dev/null | head -1)
  [ -n "$shaders" ] || { echo "No Metal shaders: install Berang, or copy its default.metallib to $bin/mlx.metallib." >&2; exit 1; }
  cp "$shaders" "$bin/mlx.metallib"
fi

python3 "$here/pauses.py" text "$out/cases.txt"
dirs=
for engine in $engines; do
  if [ "$engine" = phonon ] && [ ! -d "$HOME/Library/Application Support/PhononTTS" ]; then
    echo "Phonon isn't installed; skipping it." >&2
    continue
  fi
  "$bin/berang-say" synth "$out/cases.txt" "$out/$engine" $([ "$engine" = kitten ] && echo kitten)
  dirs="$dirs $out/$engine"
done
uv run "$here/pauses.py" score $dirs
echo "Results in $out"
