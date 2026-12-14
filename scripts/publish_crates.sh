#!/usr/bin/env bash
set -euo pipefail

# Topological publish order for Wren crates (pass --dry-run to validate without uploading)
CRATES=(
  wren-core
  wren-sim
  wren-scene
  wren-hotreload
  wren-ai
  wren-render
  wren-mcp
  wren-cli
  wren-engine
)

MODE="${1:---dry-run}"

for c in "${CRATES[@]}"; do
  echo "==> Checking package manifest: $c"
  if [[ "$MODE" == "--publish" ]]; then
    cargo publish -p "$c"
    sleep 15
  else
    cargo package --list -p "$c" --allow-dirty >/dev/null
    echo "    $c manifest OK"
  fi
done
