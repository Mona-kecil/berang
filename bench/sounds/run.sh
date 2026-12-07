#!/bin/bash
# Checks that Kitten says the words in cases.tsv as each case says, through Berang's own cleanup and phonemes.
# usage: bench/sounds/run.sh [cases.tsv]  Needs Kitten or the previous Swift Kitten's lexicons installed.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
cases="$(cd "$(dirname "${1:-$here/cases.tsv}")" && pwd)/$(basename "${1:-$here/cases.tsv}")"
cd "$here/../../mac"
../core/build-apple.sh
swift build -c release --product berang-say
bin="$(swift build -c release --show-bin-path)"

# The CLI uses the core's Kitten phonemizer. This command does not load ONNX Runtime or MLX.
"$bin/berang-say" sounds "$cases"
