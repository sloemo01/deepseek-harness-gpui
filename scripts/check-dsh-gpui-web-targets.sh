#!/usr/bin/env bash
# Two-target compile guard for the shared GPUI UI: the native host target and
# wasm32-unknown-unknown must both check clean before a Rust change commits.
# Incremental against the repository's rust/target; the first run is slow.
set -euo pipefail

root=$(git rev-parse --show-toplevel)
cd "$root/rust"

echo "check dsh-gpui-web (native host target)"
cargo check -p dsh-gpui-web
echo "check dsh-gpui-web (wasm32-unknown-unknown)"
cargo check -p dsh-gpui-web --target wasm32-unknown-unknown
