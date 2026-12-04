#!/usr/bin/env bash
# Pack and publish a GitHub release for each app folder given.
# The build number counts up per upstream version, from the releases that already exist.
# Usage: scripts/release.sh apps/<app_id>...
set -euo pipefail

for app_dir in "$@"; do
  app_id=$(basename "$app_dir")
  version=$(awk '$1 == "version:" {print $2; exit}' "$app_dir/project.yaml")
  existing=$(gh release list --limit 1000 --json tagName \
    --jq "[.[] | select(.tagName | startswith(\"$app_id-$version.\"))] | length")
  build=$((existing + 1))
  tag=$(printf '%s-%s.%04d' "$app_id" "$version" "$build")

  rm -rf dist && mkdir dist
  scripts/pack.sh "$app_dir" "$build" dist
  images=$(awk '$1 == "image:" {print "- `" $2 "`"}' "$app_dir/rootfs_common/docker-compose.yaml")
  gh release create "$tag" dist/*.upk --title "$tag" \
    --notes "$(printf 'Bundled images:\n\n%s\n\nInstall with App Center → Manual install.' "$images")"
done
