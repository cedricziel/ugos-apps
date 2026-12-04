#!/usr/bin/env bash
# Draft a catalog entry from a container image: scripts/new-app.sh <image:tag> [--id <app_id>]
set -euo pipefail
exec "$(dirname "$0")/catalog.sh" new "$@"
