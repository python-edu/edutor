#!/bin/sh
# Run as mygit on debserver. Complete the current main release and publish HTTP.
set -eu
[ "$#" -eq 0 ] || { echo 'Usage: publish-edutor' >&2; exit 2; }
repo="$HOME/edutor/edutor.git"
cd "$HOME/edutor/releases"
exec 9>.publish-edutor.lock
flock -n 9 || { echo 'Publication already running.' >&2; exit 1; }

commit=$(git --git-dir="$repo" rev-parse --verify 'refs/heads/main^{commit}')
version=$(git --git-dir="$repo" show "$commit:Cargo.toml" | sed -n 's/^version = "\([0-9][0-9.]*\)"$/\1/p')
case "$version" in ''|*[!0-9.]*) echo 'Invalid version.' >&2; exit 1 ;; esac
printf '%s\n' "$version" | grep -Eq '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$' || exit 1
tag="v$version"
source=".build-$tag-$commit"
# Refuse to move the distribution pointer backwards.
if [ -f latest.toml ]; then
    old=$(sed -n 's/^version = "\([0-9][0-9.]*\)"$/\1/p' latest.toml)
    case "$old" in ''|*[!0-9.]*) echo 'Invalid latest version.' >&2; exit 1 ;; esac
    printf '%s\n' "$old" | grep -Eq '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$' && [ "$(printf '%s\n' "$old" "$version" | sort -V | tail -n 1)" = "$version" ] || {
        echo 'Latest manifest is invalid or newer than main.' >&2; exit 1;
    }
fi
if git --git-dir="$repo" show-ref --verify --quiet "refs/tags/$tag"; then
    [ "$(git --git-dir="$repo" rev-parse "$tag^{commit}")" = "$commit" ] || {
        echo 'Release tag belongs to another commit.' >&2; exit 1;
    }
fi

tmp=$(mktemp -d ".finalize-$tag.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
cat > "$tmp/latest.toml" <<MANIFEST
version = "$version"
commit = "$commit"
directory = "$tag"
checksums = "SHA256SUMS"

[packages]
linux = "edutor-linux-x86_64.tar.gz"
windows = "edutor-windows-x86_64.zip"
MANIFEST
if [ -e "$tag" ] || [ -L "$tag" ]; then
    # A previous invocation may have completed preparation but failed HTTP publication.
    [ -d "$tag" ] && [ ! -L "$tag" ] && cmp -s "$tmp/latest.toml" "$tag/latest.toml" || {
        echo 'Existing release has different metadata; choose a new version.' >&2; exit 1;
    }
    input="$tag"
    mode=resume
else
    [ -d "$source/linux" ] && [ -d "$source/windows" ] || {
        echo "Missing Linux or Windows packages for $tag commit $commit." >&2; exit 1;
    }
    input="$source"
    mode=prepare
fi
set --
for platform in linux-x86_64 windows-x86_64; do
    case "$platform" in
        linux-*) name="edutor-$platform.tar.gz"; folder=linux; binary=edutor; installer=INSTALL.sh ;;
        windows-*) name="edutor-$platform.zip"; folder=windows; binary=edutor.exe; installer=INSTALL.ps1 ;;
    esac
    path="$input/$name"
    [ "$mode" != prepare ] || path="$input/$folder/$name"
    [ -f "$path" ] && [ ! -L "$path" ] || { echo "Missing package: $name" >&2; exit 1; }
    case "$platform" in
        linux-*)
            names=$(tar -tzf "$path")
            info=$(tar -xOzf "$path" RELEASE.txt)
            ;;
        windows-*)
            unzip -tq "$path" >/dev/null
            names=$(unzip -Z1 "$path")
            info=$(unzip -p "$path" RELEASE.txt)
            info=$(printf '%s' "$info" | tr -d '\r')
            ;;
    esac
    printf '%s\n' "$names" | grep -Fxq "$binary" || { echo "Missing binary: $name" >&2; exit 1; }
    if [ "$platform" = windows-x86_64 ]; then
        printf '%s\n' "$names" | grep -Fxq edutor-gui.exe || { echo "Missing desktop binary: $name" >&2; exit 1; }
    fi
    printf '%s\n' "$names" | grep -Fxq "$installer" || { echo "Missing installer: $name" >&2; exit 1; }
    expected=$(printf 'version=%s\ncommit=%s\nplatform=%s' "$version" "$commit" "$platform")
    [ "$info" = "$expected" ] || { echo "Wrong build metadata: $name" >&2; exit 1; }
    if [ "$mode" = prepare ]; then cp -- "$path" "$tmp/$name"; fi
    set -- "$@" "$name"
done
if [ "$mode" = prepare ]; then
    (cd "$tmp" && sha256sum "$@" > SHA256SUMS && sha256sum -c SHA256SUMS)
else
    (cd "$tag" && sha256sum "$@") > "$tmp/SHA256SUMS"
    cmp -s "$tmp/SHA256SUMS" "$tag/SHA256SUMS" || { echo 'Existing release checksum mismatch.' >&2; exit 1; }
fi
# Check the repository again before promoting; the release must still be main.
[ "$(git --git-dir="$repo" rev-parse --verify 'refs/heads/main^{commit}')" = "$commit" ] || exit 1
if ! git --git-dir="$repo" show-ref --verify --quiet "refs/tags/$tag"; then
    git --git-dir="$repo" tag -a "$tag" "$commit" -m "Edutor $tag"
fi
[ "$(git --git-dir="$repo" rev-parse "$tag^{commit}")" = "$commit" ] || exit 1
if [ "$mode" = prepare ]; then
    mv -Tn "$tmp" "$tag"
    [ ! -e "$tmp" ] || exit 1
fi
# Keep the pointer change atomic, even if a previous publication was interrupted.
pointer=$(mktemp ".latest-$tag.XXXXXX")
cp "$tag/latest.toml" "$pointer"
mv -Tf "$pointer" latest.toml
"$HOME/.bin/publish-release" edutor
# Do not delete staging unless the existing publisher succeeded.
if [ -d "$source" ]; then rm -rf -- "$source"; fi
printf '%s\n' "Edutor $tag published from $commit."
