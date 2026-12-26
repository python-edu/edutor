#!/bin/sh
# User-local Linux launcher: link the checkout, or install a released binary.
# No root privileges, configuration writes or shell startup-file edits.
set -eu

[ "$#" -le 1 ] || exit 2
script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
root=$(CDPATH= cd -- "$script_dir/.." && pwd -P)
dev_binary="$root/target/release/edutor"
bin_dir="${HOME:?HOME must be set}/.local/bin"
link="$bin_dir/ed"
installed="$bin_dir/edutor"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
desktop="$apps/edutor.desktop"

case "${1-}" in
    '') mode=dev; [ ! -f "$script_dir/RELEASE.txt" ] || mode=binary ;;
    --binary) mode=binary ;;
    --remove) mode=remove ;;
    *) printf 'Usage: %s [--binary | --remove]\n' "$0" >&2; exit 2 ;;
esac
exists() { [ -e "$1" ] || [ -L "$1" ]; }
owned_link() { [ -L "$link" ] && [ "$(readlink -- "$link")" = "$1" ]; }
owned_desktop() {
    [ -f "$desktop" ] && [ ! -L "$desktop" ] &&
        grep -Fxq 'X-Edutor-Managed=true' "$desktop"
}
if exists "$desktop" && ! owned_desktop; then
    printf 'Refusing to overwrite or remove unrelated desktop entry: %s\n' "$desktop" >&2
    exit 1
fi

if [ "$mode" = remove ]; then
    if owned_link "$dev_binary"; then
        rm -- "$link"
    elif owned_link "$installed"; then
        if [ -L "$installed" ] || { [ -e "$installed" ] && [ ! -f "$installed" ]; }; then
            echo 'Refusing to remove unrelated installed path.' >&2; exit 1
        fi
        rm -f -- "$link" "$installed"
    elif exists "$link"; then
        printf 'Refusing to remove unrelated path: %s\n' "$link" >&2
        exit 1
    fi
    if owned_desktop; then rm -- "$desktop"; fi
    printf 'Removed owned Edutor launcher and menu entry; configuration retained.\n'
    exit 0
fi

if [ "$mode" = binary ]; then
    source="$script_dir/edutor"
    binary="$installed"
else
    source="$dev_binary"
    binary="$dev_binary"
fi
if [ ! -f "$source" ] || [ ! -x "$source" ]; then
    printf 'Release binary missing: %s\n' "$source" >&2
    exit 1
fi
if exists "$link" && ! owned_link "$binary"; then
    printf 'Refusing to overwrite unrelated path: %s\n' "$link" >&2
    printf 'To switch between checkout and binary installation, remove the old Edutor launcher first.\n' >&2
    exit 1
fi
if [ "$mode" = binary ] && exists "$installed"; then
    if ! owned_link "$installed" || [ -L "$installed" ] || [ ! -f "$installed" ]; then
        printf 'Refusing to overwrite unrelated executable: %s\n' "$installed" >&2
        exit 1
    fi
fi
# The desktop entry uses an absolute, quoted executable path (spaces are OK).
# Reject special Exec escaping cases rather than emit an ambiguous command.
case "$link" in
    *'"'*|*'\'*|*'%'*|*'$'*|*'`'*|*'
'*) echo 'Unsupported character in desktop executable path.' >&2; exit 1 ;;
esac

mkdir -p -- "$bin_dir" "$apps"
tmp_binary=
tmp_desktop=$(mktemp "$apps/.edutor.XXXXXX")
trap '[ -z "$tmp_binary" ] || rm -f -- "$tmp_binary"; rm -f -- "$tmp_desktop"' EXIT
cat > "$tmp_desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Edutor
Exec="$link" --gui
Icon=accessories-text-editor
Terminal=false
Categories=Utility;TextEditor;
X-Edutor-Managed=true
DESKTOP
chmod 644 "$tmp_desktop"

if [ "$mode" = binary ]; then
    # Stage beside the final path, then replace the file atomically. Linux
    # keeps an old running executable intact until that process exits.
    tmp_binary=$(mktemp "$bin_dir/.edutor.XXXXXX")
    install -m 755 -- "$source" "$tmp_binary"
fi
if ! owned_link "$binary"; then ln -sT -- "$binary" "$link"; fi
if [ "$mode" = binary ]; then mv -fT -- "$tmp_binary" "$installed"; fi
mv -fT -- "$tmp_desktop" "$desktop"

printf 'Installed %s -> %s\n' "$link" "$binary"
printf 'Menu entry: %s (GUI)\n' "$desktop"
printf 'Keep ~/.local/bin ahead of system directories in PATH. Console: ed (or ed --gui).\n'
if [ "$mode" = dev ]; then
    printf 'Every successful release rebuild is available through ed.\n'
else
    printf 'To update, run this installer again from a newer verified package.\n'
fi
