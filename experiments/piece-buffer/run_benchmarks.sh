#!/usr/bin/env bash
# Linux benchmark: uses a private temporary directory and deletes generated data.
# Full trial needs at least 7.2 GB free, plus build artifacts.
set -euo pipefail
cd "$(dirname "$0")"
cargo build --offline --release
mkdir -p data
work=$(mktemp -d data/benchmark.XXXXXXXX)
trap 'rm -rf -- "$work"' EXIT
binary=target/release/edutor-piece-experiment
if (( $# == 0 )); then
    set -- 100000 1000000 10000000 30000000
fi
for rows in "$@"; do
    "$binary" generate "$work/input.csv" "$rows"
    "$binary" bench "$work/input.csv" "$work/snapshot" "$work/output.csv" "$rows"
    rm -- "$work/input.csv" "$work/snapshot" "$work/output.csv"
done
