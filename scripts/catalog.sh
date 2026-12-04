#!/usr/bin/env bash
# Run the catalog tool from the repo root: scripts/catalog.sh <command> [args...]
set -euo pipefail
cd "$(dirname "$0")/.."
exec cargo run -q --locked -p ugos-catalog -- "$@"
