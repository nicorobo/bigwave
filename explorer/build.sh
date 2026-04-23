#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"

echo "Building WASM package..."
cd "$PROJECT_ROOT"
wasm-pack build \
  --target web \
  --out-dir explorer/pkg \
  -- --no-default-features --features wasm,audio-decode

echo "Build complete. pkg/ is ready in explorer/."

if [[ "${1:-}" == "--serve" ]]; then
  echo "Serving at http://localhost:8080"
  cd "$SCRIPT_DIR"
  python3 -m http.server 8080
fi
