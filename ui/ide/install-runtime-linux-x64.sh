#!/bin/sh
# Install only the optional VS Code extension host resources from RSCode.
set -eu
umask 077
data=${CRAFT_IDE_DATA:-"$HOME/.craft-ide"}
case "$data" in
    /*) ;;
    *) echo 'CRAFT_IDE_DATA must be absolute' >&2; exit 1 ;;
esac
dest="$data/rscode-1.151.0.4"
if [ -e "$dest" ]; then
    echo "Already exists at $dest" >&2
    exit 1
fi
mkdir -p "$data"
work=$(mktemp -d "$data/.runtime.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
if [ "$#" = 1 ]; then
    cp -- "$1" "$work/runtime.deb"
elif [ "$#" = 0 ]; then
    curl --fail --location --proto '=https' --proto-redir '=https' \
        'https://github.com/rokartur/rscode/releases/download/v1.151.0.4/RSCode-1.151.0.4-linux-x64.deb' \
        -o "$work/runtime.deb"
else
    echo "Usage: $0 [RSCode-1.151.0.4-linux-x64.deb]" >&2
    exit 1
fi
(
    cd "$work"
    echo 'f8200207603976461a6d772dfaffe43f17c39d3366db974f9485a6712d8e22d0  runtime.deb' | sha256sum --check
    dpkg-deb --extract runtime.deb extracted
    app=extracted/usr/share/rscode/resources/app
    test -f "$app/out-exthost/bootstrap-exthost.js"
    mkdir "$app/bin"
    mv extracted/usr/share/rscode/bun "$app/bin/bun"
    mv -T -- "$app" "$dest"
)
echo "Installed RSCode resources in $dest"
# RSCode looks for its runtime alongside the packaged executable.
bin=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
if [ -x "$bin/craft-ide" ] && [ ! -e "$bin/bun" ]; then
    ln -s "$dest/bin/bun" "$bin/bun"
else
    echo 'For source builds, set CRAFT_EXT_RUNTIME=bun and add this directory to PATH'
    echo "$dest/bin"
fi
