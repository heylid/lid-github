#!/usr/bin/env bash
# Builds the hooks component to dist/github.wasm (+ SHA256SUMS), reproducibly: a pinned
# toolchain (rust-toolchain.toml), Cargo.lock, no paths in the output (remapped), no debug
# info, one codegen unit.
#
# The core module is built for wasm32-unknown-unknown, not wasm32-wasip2: Rust's std for
# wasip2 imports wasi:cli, wasi:io and wasi:clocks, which the hooks host does not link.
# tools/componentize wraps the module into a component with no WASI adapter.
#
# CARGO_CMD picks the cargo to run (default `cargo`).
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
cargo=${CARGO_CMD:-cargo}
target_dir=${CARGO_TARGET_DIR:-$root/target}
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rustup_home=${RUSTUP_HOME:-$HOME/.rustup}

$cargo build --locked --release -p componentize

# Only the wasm target's crates get these flags (with --target, build scripts and proc macros
# don't), so the host build's cache is not disturbed.
export RUSTFLAGS="--remap-path-prefix=$root=/lid-github --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$rustup_home=/rustup"

mkdir -p dist
rm -f dist/github.wasm dist/SHA256SUMS
$cargo build --locked --release --target wasm32-unknown-unknown -p lid-github-hooks
"$target_dir/release/componentize" "$target_dir/wasm32-unknown-unknown/release/github_hooks.wasm" dist/github.wasm
(cd dist && sha256sum -- *.wasm > SHA256SUMS && cat SHA256SUMS)
