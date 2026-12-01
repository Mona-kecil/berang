#!/bin/sh
# Scores what Berang reads from the saved pages in mac/Tests/TextGrabTests/Pages: page order, and checks.tsv.
# usage: bench/reading/run.sh [page ...]
set -e
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../../mac"
swift build -c release -q --product berang-grab
python3 -I "$here/score.py" "$(swift build -c release --show-bin-path)/berang-grab" "$@"
