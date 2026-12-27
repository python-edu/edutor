#!/bin/sh
# Build the native combined GUI/TUI Linux package from a clean commit.
set -eu
[ "$#" -le 1 ] || { echo 'Usage: package-linux.sh [--upload]' >&2; exit 2; }
case "${1-}" in
    '') upload=no ;;
    --upload) upload=yes ;;
    *) echo 'Usage: package-linux.sh [--upload]' >&2; exit 2 ;;
esac
cd "$(dirname "$0")/.."
[ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] || {
    echo 'Build on x86-64 Linux.' >&2; exit 1;
}
status=$(git status --porcelain)
[ -z "$status" ] || { echo 'Commit changes before packaging.' >&2; exit 1; }
version=$(sed -n 's/^version = "\([0-9][0-9.]*\)"$/\1/p' Cargo.toml)
case "$version" in ''|*[!0-9.]*) echo 'Invalid version.' >&2; exit 1 ;; esac
printf '%s\n' "$version" | grep -Eq '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$' || exit 1
commit=$(git rev-parse HEAD)
require_remote_main() {
    remote_main=$(git ls-remote --exit-code origin refs/heads/main)
    [ "$(printf '%s\n' "$remote_main" | cut -f1)" = "$commit" ] || {
        echo 'HEAD must match origin main before uploading.' >&2; exit 1;
    }
}
if [ "$upload" = yes ]; then
    require_remote_main
    just test
fi
out="$PWD/dist/v$version"
mkdir -p "$out"
stage=$(mktemp -d "$out/.package.XXXXXX")
trap 'rm -rf -- "$stage"; rm -f -- "$stage.tar.gz"' EXIT
cargo build --locked --release --features gui --target-dir target/package --target x86_64-unknown-linux-gnu
install -m 755 target/package/x86_64-unknown-linux-gnu/release/edutor "$stage/edutor"
cp README.md "$stage/"
install -m 755 scripts/install-user.sh "$stage/INSTALL.sh"
printf 'version=%s\ncommit=%s\nplatform=linux-x86_64\n' "$version" "$commit" > "$stage/RELEASE.txt"
name=edutor-linux-x86_64.tar.gz
# If licensing files are supplied, include them in the binary package.
for file in LICENSE LICENSE.txt THIRD_PARTY_NOTICES THIRD_PARTY_NOTICES.txt; do
    if [ -f "$file" ]; then cp "$file" "$stage/"; fi
done
# The embedded MPL-2.0 tutorial is distributed with its corresponding source.
mkdir "$stage/tutorial-source"
cp runtime/tutorial/tutorial.txt runtime/tutorial/LICENSE runtime/tutorial/UPSTREAM.txt "$stage/tutorial-source/"
# Store the archive outside its input directory.
(cd "$stage" && tar -czf "$stage.tar.gz" -- *)
mv -f "$stage.tar.gz" "$out/$name"
printf '%s\n' "$out/$name"

if [ "$upload" = yes ]; then
    status=$(git status --porcelain)
    [ -z "$status" ] && [ "$(git rev-parse HEAD)" = "$commit" ] || {
        echo 'Checkout changed during packaging.' >&2; exit 1;
    }
    require_remote_main
    remote=".build-v$version-$commit"
    incoming=$(ssh -o BatchMode=yes mygit "set -eu; cd ~/edutor/releases; mkdir -p '$remote'; mktemp -d '$remote/.linux.XXXXXX'")
    case "$incoming" in "$remote/.linux."*) ;; *) exit 1 ;; esac
    suffix=${incoming#"$remote/.linux."}
    case "$suffix" in ''|*[!a-zA-Z0-9]*) exit 1 ;; esac
    scp -o BatchMode=yes "$out/$name" "mygit:edutor/releases/$incoming/"
    ssh -o BatchMode=yes mygit "set -eu; cd ~/edutor/releases; test ! -e '$remote/linux'; test ! -L '$remote/linux'; mv -Tn '$incoming' '$remote/linux'; test ! -e '$incoming'"
    printf '%s\n' "Linux package ready on mygit: $remote/linux"
fi
