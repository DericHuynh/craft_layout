#!/bin/sh
# Fetch the layout parts of web-platform-tests at a pinned revision into
# target/wpt (a sparse, blobless checkout: about 8,000 files).
set -eu
REV=47fcb9dc6de80bf9338b764e6a38531e37889040
root=$(cd "$(dirname "$0")/../.." && pwd)
dest="$root/target/wpt"
if [ -d "$dest/.git" ] && [ "$(git -C "$dest" rev-parse HEAD)" = "$REV" ]; then
  echo "web-platform-tests already at $REV"
  exit 0
fi
rm -rf "$dest"
git init -q "$dest"
git -C "$dest" remote add origin https://github.com/web-platform-tests/wpt.git
git -C "$dest" config core.sparseCheckout true
cat > "$dest/.git/info/sparse-checkout" <<'EOF'
/resources/check-layout-th.js
/resources/testharness.js
/resources/testharnessreport.js
/fonts/Ahem.ttf
/fonts/ahem.css
/css/css-flexbox/
/css/css-grid/
/css/css-sizing/
/css/css-align/
/css/css-position/
/css/CSS2/normal-flow/
/css/support/
EOF
git -C "$dest" fetch -q --depth 1 --filter=blob:none origin "$REV"
git -C "$dest" checkout -q FETCH_HEAD
echo "fetched web-platform-tests at $REV into $dest"
