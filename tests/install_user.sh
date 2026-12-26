#!/bin/sh
# Exercise the Linux developer launcher without Cargo or the real user HOME.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export HOME="$tmp/home with spaces"
export XDG_DATA_HOME="$HOME/.local/share"
checkout="$tmp/checkout with spaces"
mkdir -p "$HOME" "$checkout/scripts" "$checkout/target/release"
cp "$root/scripts/install-user.sh" "$checkout/scripts/"
installer="$checkout/scripts/install-user.sh"
binary="$checkout/target/release/edutor"
link="$HOME/.local/bin/ed"
installed="$HOME/.local/bin/edutor"
desktop="$XDG_DATA_HOME/applications/edutor.desktop"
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
grep -Fxq "Exec=\"$link\" --gui" "$desktop"
grep -Fxq 'Terminal=false' "$desktop"
if command -v desktop-file-validate >/dev/null 2>&1; then desktop-file-validate "$desktop"; fi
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
[ ! -L "$link" ] && [ -x "$binary" ] && [ ! -e "$desktop" ]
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
rm "$link"

# A real binary package uses the same launcher and menu entry, without Cargo.
package="$tmp/package with spaces"
mkdir "$package"
cp "$installer" "$package/INSTALL.sh"
cp "$binary" "$package/edutor"
printf 'version=0.0.21\n' > "$package/RELEASE.txt"
sh "$package/INSTALL.sh"
[ "$(readlink "$link")" = "$installed" ]
[ "$(ed --version)" = 'second:--version' ]
[ "$(edutor --version)" = 'second:--version' ]
grep -Fxq "Exec=\"$link\" --gui" "$desktop"
cat > "$package/edutor" <<'STUB'
#!/bin/sh
printf 'updated:%s\n' "$1"
STUB
chmod +x "$package/edutor"
sh "$package/INSTALL.sh"
[ "$(ed --version)" = 'updated:--version' ]
sh "$package/INSTALL.sh" --remove
[ ! -e "$installed" ] && [ ! -L "$link" ] && [ ! -e "$desktop" ]
[ -x "$binary" ] && [ -x "$package/edutor" ]

# Never overwrite an unrelated desktop entry or standalone executable.
printf 'personal desktop\n' > "$desktop"
if "$installer"; then exit 1; fi
[ "$(cat "$desktop")" = 'personal desktop' ] && [ ! -L "$link" ]
rm "$desktop"
printf 'personal executable\n' > "$installed"
if sh "$package/INSTALL.sh"; then exit 1; fi
[ "$(cat "$installed")" = 'personal executable' ] && [ ! -L "$link" ]
printf 'User launcher tests passed.\n'
