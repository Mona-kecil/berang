#!/bin/sh
# Times each voice two ways on this Mac, alternating, REPS rounds: as the Mac app runs it (Phonon on Core ML, Kitten
# and Pocket on the GPU through MLX, via `berang-say time`) and as a Linux or Windows build would (on the CPU, via
# bench/adapters). Writes results_gpu_vs_cpu/<engine>/<gpu|cpu>/r<n>.json; gpu_vs_cpu.py prints the table.
# Needs: bench/setup.sh's environments, berang-say built in mac/.xcbuild, and Pocket's MLX model in POCKET_MLX.
set -e
cd "$(dirname "$0")"
REPS=${REPS:-5}
THREADS=${THREADS:-4}
SAY=../mac/.xcbuild/Build/Products/Release/berang-say
POCKET_MLX=${POCKET_MLX:?set POCKET_MLX to the downloaded mlx-community/pocket-tts folder}
out=results_gpu_vs_cpu

gpu() {
  mkdir -p "$out/$1/gpu"
  [ -f "$out/$1/gpu/r$2.json" ] && return
  # berang-say finds MLX's Metal shaders beside it.
  (cd "$(dirname "$SAY")" && /usr/bin/time -l ./berang-say time "$1" "$OLDPWD/corpus.json" "$POCKET_MLX") \
    > "$out/$1/gpu/r$2.json" 2> "$out/$1/gpu/r$2.err"
}

cpu() {
  adapter=$1; [ "$1" = kitten ] && adapter=kitten2_nano
  dir="$out/$1/cpu/r$2"
  [ -f "$dir/metrics.json" ] && return
  mkdir -p "$out/$1/cpu"
  OMP_NUM_THREADS=$THREADS RAYON_NUM_THREADS=$THREADS VECLIB_MAXIMUM_THREADS=$THREADS TOKENIZERS_PARALLELISM=false \
    HF_HOME="$PWD/models/$adapter/hf" HF_HUB_DISABLE_TELEMETRY=1 \
    /usr/bin/time -l "envs/$adapter/bin/python" "adapters/$adapter.py" --corpus corpus.json --out "$dir" --threads "$THREADS" \
    2> "$dir.err" || { mkdir -p "$dir"; cat "$dir.err" >&2; exit 1; }
}

r=0
while [ $r -lt "$REPS" ]; do
  for engine in phonon kitten pocket; do
    # Alternate which side goes first, so warmup and drift favor neither.
    if [ $((r % 2)) -eq 0 ]; then gpu $engine $r; cpu $engine $r; else cpu $engine $r; gpu $engine $r; fi
    echo "$engine r$r done" >&2
  done
  r=$((r + 1))
done
