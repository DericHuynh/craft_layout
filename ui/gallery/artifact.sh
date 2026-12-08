#!/bin/sh
# Assemble the gallery as one artifact page (www/artifact.html, served as
# index.html beside craft_ui_gallery_bg.wasm): the page's header, the module
# glue wasm-bindgen wrote, the canvas host, and the start, in one module.
# Run after build.sh (pass its features, e.g. `./build.sh flat-layout`).
set -e
cd "$(dirname "$0")"
page=www/artifact.html
header=$(mktemp); start=$(mktemp)
sed -n '1,/^<script type="module">$/p' "$page" > "$header"
sed -n '/^\/\/ --- start ---$/,$p' "$page" > "$start"
{
  cat "$header"
  # The glue, its exports kept: the start reads them by name.
  cat www/craft_ui_gallery.js
  # The host, its imports already in scope.
  cat ../web/craft-canvas.js
  cat "$start"
} > "$page.new"
mv "$page.new" "$page"
rm -f "$header" "$start"
ls -l "$page" www/craft_ui_gallery_bg.wasm
