#!/bin/sh
# Regenerate tests/traversal/xml from tests/traversal/fixtures with Chrome.
#
# Uses Taffy's fixture generator (gentest), from the checkout that
# benchmarks/conformance/fetch.sh makes, in a private copy under
# target/traversal-gen whose browser is the system's Chromium and
# ChromeDriver (CHROMIUM and CHROMEDRIVER override them). Keeps each
# fixture's border-box, left-to-right variant.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
taffy="$root/target/taffy-fixtures"
gen="$root/target/traversal-gen"
chromium=${CHROMIUM:-/usr/bin/chromium}
chromedriver=${CHROMEDRIVER:-/usr/bin/chromedriver}
[ -d "$taffy/scripts/gentest" ] || "$root/benchmarks/conformance/fetch.sh"

rm -rf "$gen/test_fixtures" "$gen/tests"
mkdir -p "$gen/test_fixtures/traversal" "$gen/tests"
if [ ! -d "$gen/scripts" ]; then
  cp -r "$taffy/scripts" "$gen/scripts"
  rm -rf "$gen/scripts/gentest/target"
fi
# The system browser instead of a Chrome for Testing download.
python3 - "$gen/scripts/getchrome/src/lib.rs" "$chromium" "$chromedriver" <<'EOF'
import sys
path, chrome, driver = sys.argv[1:]
source = open(path).read()
start = source.index("pub fn download_default() -> io::Result<ChromeForTesting> {")
end = source.index("\n}\n", start) + 3
body = ('pub fn download_default() -> io::Result<ChromeForTesting> {\n'
        f'    Ok(ChromeForTesting {{ version: "system".into(), chrome: "{chrome}".into(), chromedriver: "{driver}".into() }})\n'
        '}\n')
open(path, "w").write(source[:start] + body + source[end:])
EOF
# gentest ends with `cargo fmt` in its repository root; from here that
# finds this crate's manifest and formats it, which this project never does.
sed -i '/match Command::new("cargo").arg("fmt")/,/^    }$/d' "$gen/scripts/gentest/src/main.rs"
if grep -q '"fmt"' "$gen/scripts/gentest/src/main.rs"; then
  echo "could not remove gentest's cargo fmt" >&2
  exit 1
fi
cp "$root"/tests/traversal/fixtures/*.html "$gen/test_fixtures/traversal/"
(cd "$gen/scripts/gentest" && cargo run --quiet --release)

rm -rf "$root/tests/traversal/xml"
mkdir -p "$root/tests/traversal/xml"
for xml in "$gen"/tests/xml/traversal/*__border_box_ltr.xml; do
  name=$(basename "$xml" __border_box_ltr.xml)
  cp "$xml" "$root/tests/traversal/xml/$name.xml"
done
echo "wrote $(ls "$root/tests/traversal/xml" | wc -l) fixtures to tests/traversal/xml"
