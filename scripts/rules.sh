#!/usr/bin/env bash
# Makes web/src/lib/rules.wasm, the rules the site shares with the app.
# Needs `rustup target add wasm32-unknown-unknown`. TOOLCHAIN picks another Rust than the app's.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo ${TOOLCHAIN:++$TOOLCHAIN} rustc -q -p rules --release --target wasm32-unknown-unknown --crate-type cdylib \
  --config 'profile.release.opt-level="z"' --config 'profile.release.panic="abort"' --config 'profile.release.lto="fat"' \
  -- --remap-path-prefix "$HOME=~"
cp target/wasm32-unknown-unknown/release/rules.wasm web/src/lib/rules.wasm
