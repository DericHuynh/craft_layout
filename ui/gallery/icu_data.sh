#!/bin/sh
# Regenerate icu_data/: ICU4X's compiled data cut to the locales the
# gallery ships. Numeric examples can select other formatting regions,
# so their decimal and cardinal-plural data come from the full ICU4X
# crates. .cargo/config.toml points ICU4X_DATA_DIR here, so every
# icu_*_data crate in the build reads this instead of its every-locale data
# (0.67 MB less wasm). Another region falls back to the root locale's
# formats for the remaining data.
#
# Run after the ICU4X crates change version. Needs icu4x-datagen at the
# version of the data crates in Cargo.lock (`cargo install icu4x-datagen
# --version X`, which also puts icu_provider_source, whose tzdb this reads,
# in the cargo registry) and the CLDR JSON zip it was tested with: set CLDR_ZIP to a
# downloaded copy, or the script fetches it with curl.
set -e
cd "$(dirname "$0")"
LOCALES="${LOCALES:-en}"

# The ICU4X data crates in the build, as their source directories.
crates=$(cargo metadata --format-version 1 | tr ',' '\n' | sed -n 's#^"manifest_path":"\(.*/icu_[a-z_]*_data-[0-9.]*\)/Cargo.toml"$#\1#p' | sort -u)
version=$(echo "$crates" | head -n 1 | sed 's/.*-//')
registry=$(dirname "$(echo "$crates" | head -n 1)")

# Every marker those crates carry, as datagen names it (calendar_week_v1 is
# CalendarWeekV1): the client crates build an impl for each, so each must be
# here. Less those their client crates use only under ICU4X's `unstable`
# feature, which datagen refuses without it.
unstable=$(for crate in $crates; do client=$(echo "$crate" | sed 's/_data-/-/'); grep -rhA1 'feature = "unstable"' "$client/src" || true; done | sed -n 's/.*impl_\([a-z0-9_]*\)!.*/\1/p' | sort -u)
markers=$(for crate in $crates; do ls "$crate/data"; done | sed -n 's/\.rs\.data$//p' | sort -u | grep -vxF "$unstable" | awk -F_ '{ for (i = 1; i <= NF; i++) printf "%s", toupper(substr($i, 1, 1)) substr($i, 2); print "" }')

# Sources: CLDR, and the time zone database that icu_provider_source ships
# for its tests (the one this datagen was tested with).
if [ -z "$CLDR_ZIP" ]; then
  tag=$(sed -n 's/.*TESTED_CLDR_TAG: &.static str = "\(.*\)";/\1/p' "$registry/icu_provider_source-$version/src/lib.rs")
  CLDR_ZIP=$(mktemp -d)/cldr.zip
  curl -sSfL -o "$CLDR_ZIP" "https://github.com/unicode-org/cldr-json/releases/download/$tag/cldr-$tag-json-full.zip"
fi

icu4x-datagen --format baked --overwrite --out icu_data \
  --locales $LOCALES --markers $markers \
  --cldr-root "$CLDR_ZIP" --tzdb-root "$registry/icu_provider_source-$version/tests/data/tzdb"
# The number field exposes multiple digit systems and localized unit labels.
for marker in decimal_digits_v1 decimal_symbols_v1; do
  cp "$registry/icu_decimal_data-$version/data/$marker.rs.data" icu_data/
done
cp "$registry/icu_plurals_data-$version/data/plurals_cardinal_v1.rs.data" icu_data/
du -sh icu_data
