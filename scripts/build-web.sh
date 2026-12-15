#!/usr/bin/env bash
# Builds waveyview's browser version into crates/wavey_viewer/web/pkg, next to the
# page that loads it. Needs the wasm target and a wasm-bindgen CLI of the same
# version as the `wasm-bindgen` crate in Cargo.lock:
#   rustup target add wasm32-unknown-unknown
#   cargo install wasm-bindgen-cli --version <that version> --locked
# Then serve it (the page cannot reach Roblox's CDNs itself, see
# crates/wavey_viewer/src/serve.rs):
#   waveyview --serve crates/wavey_viewer/web [place.rbxl]
set -euo pipefail
cd "$(dirname "$0")/.."
target="${CARGO_TARGET_DIR:-target}"
# `cargo rustc` rather than a `cdylib` in Cargo.toml: every native build of
# the crate would otherwise link a shared library nobody loads.
cargo rustc -p wavey_viewer --lib --release --target wasm32-unknown-unknown --crate-type cdylib
wasm-bindgen --target web --no-typescript \
  --out-dir crates/wavey_viewer/web/pkg \
  "$target/wasm32-unknown-unknown/release/wavey_viewer.wasm"
echo "built crates/wavey_viewer/web — serve it with: waveyview --serve crates/wavey_viewer/web [place.rbxl]"
