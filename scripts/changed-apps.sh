#!/usr/bin/env bash
# Print the app folders that changed since their latest release tag (or were never released).
# Comparing against tags, not the previous push, means a skipped or cancelled run is caught up next time.
set -euo pipefail

find apps -mindepth 1 -maxdepth 1 -type d | sort | while read -r dir; do
  app_id=$(basename "$dir")
  last=$(git tag --list "$app_id-*" --sort=-creatordate | head -n1)
  if [ -z "$last" ] || ! git diff --quiet "$last" HEAD -- "$dir"; then
    echo "$dir"
  fi
done
