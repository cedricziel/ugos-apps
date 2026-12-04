#!/usr/bin/env bash
# Check catalog entries against the policy: scripts/validate.sh [<app_id>...]
set -euo pipefail
exec "$(dirname "$0")/catalog.sh" validate "$@"
