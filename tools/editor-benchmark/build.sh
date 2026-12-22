#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 1 || $# -gt 3 ]]; then
    printf 'Usage: %s <build-dir> [<Rune checkout> [Craft checkout]]\n' "$0" >&2
    printf "Without a Rune checkout, only Craft's adapter.\n" >&2
    exit 2
fi
source_dir=$(cd "$(dirname "$0")" && pwd)
adapters=(craft)
if [[ $# -gt 1 ]]; then
    rune_dir=$(cd "$2" && pwd)
    adapters=(craft gpui rune)
fi
craft_dir=$(cd "${3:-$source_dir/../..}" && pwd)
mkdir -p "$1"
build_dir=$(cd "$1" && pwd)
cargo=${EDITOR_CARGO:-cargo}
profile=${EDITOR_PROFILE:-release}
jobs=${EDITOR_JOBS:-2}

if [[ $# -gt 1 && $(git -C "$rune_dir" rev-parse HEAD) != f73f29c6329c522090b5f91b88c2f586a02a68c1 ]]; then
    printf 'Use Rune f73f29c6329c522090b5f91b88c2f586a02a68c1.\n' >&2
    exit 2
fi

for adapter in "${adapters[@]}"; do
    mkdir -p "$build_dir/$adapter/src"
    cp "$source_dir/$adapter.rs" "$build_dir/$adapter/src/main.rs"
    cp "$source_dir/workload.rs" "$build_dir/$adapter/src/workload.rs"
    cat > "$build_dir/$adapter/Cargo.toml" <<MANIFEST
[package]
name = "editor-$adapter"
version = "0.1.0"
edition = "2024"
publish = false

[workspace]

[dependencies]
MANIFEST
done

for adapter in "${adapters[@]:1}"; do
    if [[ ! -f $build_dir/$adapter/Cargo.lock ]]; then
        cp "$source_dir/locks/$adapter.lock" "$build_dir/$adapter/Cargo.lock"
    fi
done
if [[ ! -f $build_dir/craft/Cargo.lock ]]; then
    cp "$craft_dir/ui/Cargo.lock" "$build_dir/craft/Cargo.lock"
fi
cat >> "$build_dir/craft/Cargo.toml" <<MANIFEST
craft_ui = { path = "$craft_dir/ui", features = ["syntax", "tailwind"] }
MANIFEST
if [[ $# -gt 1 ]]; then
cat >> "$build_dir/gpui/Cargo.toml" <<MANIFEST
gpui = { package = "gpui-pre", version = "=0.3.12", default-features = false, features = ["test-support"] }
gpui_wgpu = { package = "gpui-pre-wgpu", version = "=0.3.12" }
rune-highlights = { path = "$rune_dir/crates/rune-highlights" }
MANIFEST
cat >> "$build_dir/rune/Cargo.toml" <<MANIFEST
rune = { path = "$rune_dir/crates/rune", default-features = false, features = ["headless", "text-full", "retained-paint", "partial-damage", "text-edit", "virtual-list"] }
rune-kit-core = { path = "$rune_dir/crates/rune-kit-core", default-features = false, features = ["code-editor", "syntax"] }
MANIFEST
fi

export EDITOR_FONT="$craft_dir/ui/assets/fonts/Inter.ttf"
export CARGO_INCREMENTAL=0
args=(--profile "$profile" -j "$jobs")
if [[ ${CARGO_NET_OFFLINE:-false} == true ]]; then
    args+=(--offline)
fi
for adapter in "${adapters[@]}"; do
    "$cargo" +1.100.1 build "${args[@]}" --target-dir "$build_dir/target-$adapter" \
        --manifest-path "$build_dir/$adapter/Cargo.toml"
done
