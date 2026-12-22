#!/bin/sh
# Assemble the gallery as one artifact page (www/artifact.html, served as
# index.html beside craft_ui_gallery_bg.wasm): the page's header, the module
# glue wasm-bindgen wrote, the canvas host, and the start, in one module.
# Run after build.sh.
set -e
cd "$(dirname "$0")"
page=www/artifact.html

{
  # The same pre-Wasm loading boundary for both entry points.
  sed -n '1,/^<script type="module">$/p' www/index.html
  # The glue, its exports kept: the start reads them by name.
  cat www/craft_ui_gallery.js
  # The host, its imports already in scope.
  cat ../web/craft-canvas.js
  cat <<'START'
// --- start ---
try {
  window.craft = await runWebGPU(document.getElementById('app'), {
    default: () => __wbg_init({ module_or_path: './craft_ui_gallery_bg.wasm' }),
    craft_gpu_attach, craft_gpu_frame,
  }, { status: document.getElementById('status') });
} catch (error) {
  console.error(error);
}
</script>
</body>
</html>
START
} > "$page.new"
mv "$page.new" "$page"
ls -l "$page" www/craft_ui_gallery_bg.wasm
