#!/bin/sh
# Exercise the Linux developer launcher without Cargo or the real user HOME.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export HOME="$tmp/home with spaces"
checkout="$tmp/checkout with spaces"
mkdir -p "$HOME" "$checkout/scripts" "$checkout/target/release"
cp "$root/scripts/install-user.sh" "$checkout/scripts/"
installer="$checkout/scripts/install-user.sh"
binary="$checkout/target/release/edutor"
link="$HOME/.local/bin/ed"
cd "$tmp"
export PATH="$HOME/.local/bin:$PATH"

# Missing binary must not install a broken link.
if "$installer"; then exit 1; fi
[ ! -e "$link" ] && [ ! -L "$link" ]

cat > "$binary" <<'STUB'
#!/bin/sh
printf 'first:%s:%s\n' "$PWD" "$1"
STUB
chmod +x "$binary"
"$installer"
"$installer" # idempotent
[ "$(readlink "$link")" = "$binary" ]
[ "$(ed 'name with spaces.txt')" = "first:$tmp:name with spaces.txt" ]

# Replacing the binary at its stable path, as Cargo does, updates the link.
cat > "$binary.new" <<'STUB'
#!/bin/sh
printf 'second:%s\n' "$1"
STUB
chmod +x "$binary.new"
mv "$binary.new" "$binary"
[ "$(ed '--version')" = 'second:--version' ]

"$installer" --remove
[ ! -L "$link" ] && [ -x "$binary" ]
"$installer" --remove # idempotent

# Neither installation nor removal may overwrite/delete an unrelated path.
printf 'personal file\n' > "$link"
if "$installer"; then exit 1; fi
if "$installer" --remove; then exit 1; fi
[ "$(cat "$link")" = 'personal file' ]
rm "$link"
ln -s "$tmp/other" "$link"
if "$installer"; then exit 1; fi
if "$installer" --remove; then exit 1; fi
[ "$(readlink "$link")" = "$tmp/other" ]
printf 'User launcher tests passed.\n'
