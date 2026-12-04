#!/usr/bin/env bash
# Print the app folders that changed between two commits and still exist.
# A missing or all-zero base (first push of a branch) means every app.
set -euo pipefail

base=${1:-}
head=${2:-HEAD}
if [ -z "$base" ] || [ "$base" = 0000000000000000000000000000000000000000 ]; then
  find apps -mindepth 1 -maxdepth 1 -type d | sort
  exit 0
fi
git diff --name-only "$base" "$head" -- apps/ | cut -d/ -f1-2 | sort -u | while read -r dir; do
  [ -d "$dir" ] && echo "$dir"
done
