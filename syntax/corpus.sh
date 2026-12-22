#!/bin/sh
# Fetch the corpus the grammars are tested on (`tests/javascript.rs` and the
# others that call `corpus_files`): published packages and repositories, each
# pinned in corpus.txt by its hash. It lands in ext/ at the repository's root,
# which git ignores. Run again, it fetches only what is not there.
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
out=${1:-"$here/../ext"}
mkdir -p "$out"
while read -r kind name pin rest; do
    case "$kind" in ''|'#'*) continue ;; esac
    dest="$out/$(echo "$name" | tr -d @ | tr / -)"
    [ "$(cat "$dest/.pin" 2>/dev/null)" = "$pin $rest" ] && continue
    rm -rf "$dest"
    mkdir "$dest"
    echo "$name $pin"
    case "$kind" in
        # name, version, its sha512 as the registry gives it
        npm)
            curl -sSf --retry 3 -o "$dest/package.tgz" "https://registry.npmjs.org/$name/-/${name##*/}-$pin.tgz"
            sum="sha512-$(openssl dgst -sha512 -binary "$dest/package.tgz" | base64 | tr -d '\n')"
            [ "$sum" = "$rest" ] || { echo "$name $pin: $sum, not $rest" >&2; exit 1; }
            tar -xzf "$dest/package.tgz" -C "$dest" --no-same-owner
            rm "$dest/package.tgz"
            ;;
        # owner/repository, commit (which git checks), the folders to take
        github)
            git init -q "$dest"
            git -C "$dest" remote add origin "https://github.com/$name"
            git -C "$dest" sparse-checkout set --cone $rest
            git -C "$dest" fetch -q --depth 1 --filter=blob:none origin "$pin" </dev/null
            git -C "$dest" checkout -q FETCH_HEAD </dev/null
            rm -rf "$dest/.git"
            ;;
        *) echo "corpus.txt: what is $kind?" >&2; exit 1 ;;
    esac
    echo "$pin $rest" > "$dest/.pin"
done < "$here/corpus.txt"
