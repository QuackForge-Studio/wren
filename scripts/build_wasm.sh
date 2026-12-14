#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

cargo build --target wasm32-unknown-unknown --profile wasm-release -p wren-wasm
mkdir -p website/public
cp target/wasm32-unknown-unknown/wasm-release/wren_wasm.wasm website/public/wren_wasm.wasm
ls -lh website/public/wren_wasm.wasm
