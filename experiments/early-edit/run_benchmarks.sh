#!/usr/bin/env bash
# Linux. The full trial needs about 7.2 GB free, plus build artifacts.
set -euo pipefail
cd "$(dirname "$0")"
cargo build --offline --release
mkdir -p data
work=$(mktemp -d data/benchmark.XXXXXXXX)
trap 'rm -rf -- "$work"' EXIT
binary=target/release/edutor-early-edit
if (( $# == 0 )); then
    set -- 1000000 30000000
fi
for rows in "$@"; do
    "$binary" generate "$work/input.csv" "$rows"
    "$binary" bench "$work/input.csv" "$work/snapshot" "$work/output.csv" "$rows"
    rm -- "$work/input.csv" "$work/snapshot" "$work/output.csv"
done
