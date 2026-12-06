#!/bin/bash
# Times this spike against the Python ONNX adapter on bench/corpus.json, alternating the two for N rounds, after
# waiting for the machine to be quiet. Both load the same ONNX Runtime library, so the runtime is not the difference.
#
# usage: spikes/kitten-rust/scripts/bench.sh <out-dir> [rounds]
# env:   BERANG_BENCH  the checkout holding bench/ and its Python env and models (default: this checkout)
#        MAX_LOAD      the 1-minute load average to wait under (default 2)
set -euo pipefail

here="$(cd "$(dirname "$0")/.." && pwd)"
out="$(mkdir -p "$1" && cd "$1" && pwd)"
rounds="${2:-5}"
bench="${BERANG_BENCH:-$here/../..}/bench"
py="$bench/envs/kitten2_nano/bin/python"
ort="$bench/envs/kitten2_nano/lib/python3.12/site-packages/onnxruntime/capi/libonnxruntime.1.32.0.dylib"
snapshot="$(echo "$bench"/models/kitten2_nano/hf/hub/models--KittenML--kitten-tts-2-nano/snapshots/*)"
passages="para,long"

export KITTEN_MODEL="$snapshot" ORT_DYLIB_PATH="$ort"
export HF_HOME="$bench/models/kitten2_nano/hf" HF_HUB_CACHE="$bench/models/kitten2_nano/hf/hub" HF_HUB_OFFLINE=1

load() { sysctl -n vm.loadavg | awk '{print $2}'; }
quiet() {
  for _ in $(seq 1 120); do
    awk -v l="$(load)" -v m="${MAX_LOAD:-2}" 'BEGIN { exit !(l < m) }' && return 0
    sleep 5
  done
  echo "load stayed at $(load) for 10 minutes" >&2
  return 1
}

rust() { "$here/target/release/kitten-rust" bench "$bench/corpus.json" "$out/rust-$1" --passages "$passages" --threads 4; }
python() { "$py" -I "$bench/adapters/kitten2_nano.py" --corpus "$bench/corpus.json" --out "$out/python-$1" --threads 4 --passages "$passages" >/dev/null 2>&1; }

: >"$out/loads.tsv"
for i in $(seq 1 "$rounds"); do
  if ((i % 2)); then order="rust python"; else order="python rust"; fi
  for side in $order; do
    quiet
    echo -e "$i\t$side\t$(load)" >>"$out/loads.tsv"
    "$side" "$i"
    echo -e "$i\t$side\t$(load)\tafter" >>"$out/loads.tsv"
  done
done
python3 -I "$here/scripts/summarize_bench.py" "$out" "$rounds"
