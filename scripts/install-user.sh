#!/bin/sh
# Linux development checkout launcher. Never copy or replace the release binary.
# No root privileges, config writes, or shell startup-file edits.
set -eu

case "${1-}" in
    ""|--remove) ;;
    *) printf 'Usage: %s [--remove]\n' "$0" >&2; exit 2 ;;
esac
[ "$#" -le 1 ] || exit 2
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
binary="$root/target/release/edutor"
bin_dir="${HOME:?HOME must be set}/.local/bin"
link="$bin_dir/ed"

owned_link() {
    [ -L "$link" ] && [ "$(readlink -- "$link")" = "$binary" ]
}

if [ "${1-}" = --remove ]; then
    if owned_link; then
        rm -- "$link"
        printf 'Removed %s\n' "$link"
    elif [ -e "$link" ] || [ -L "$link" ]; then
        printf 'Refusing to remove unrelated path: %s\n' "$link" >&2
        exit 1
    fi
    exit 0
fi

if [ ! -f "$binary" ] || [ ! -x "$binary" ]; then
    printf 'Release binary missing; build from %s with cargo build --release --features gui\n' "$root" >&2
    exit 1
fi

mkdir -p -- "$bin_dir"
if ! owned_link; then
    if [ -e "$link" ] || [ -L "$link" ]; then
        printf 'Refusing to overwrite existing path: %s\n' "$link" >&2
        exit 1
    fi
    ln -sT -- "$binary" "$link"
fi

printf 'Installed %s -> %s\n' "$link" "$binary"
printf 'Keep ~/.local/bin ahead of system directories in PATH.\n'
printf 'Every successful release rebuild is available through ed; no reinstall required.\n'
