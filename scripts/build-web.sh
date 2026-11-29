#!/usr/bin/env bash
# Builds the npm package, ions-rs, into pkg/. Needs the wasm32-unknown-unknown target and the
# wasm-bindgen CLI at the version Cargo.lock has.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --profile web --target wasm32-unknown-unknown -p ions-web
rm -rf pkg
wasm-bindgen --target web --remove-name-section --remove-producers-section --out-dir pkg target/wasm32-unknown-unknown/web/ions_web.wasm
cp crates/ions-web/npm/* pkg/
