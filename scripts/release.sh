#!/usr/bin/env bash
# Pack and publish a GitHub release for each app folder given.
# The build number is one above the highest existing build tag for that upstream version.
# Usage: scripts/release.sh apps/<app_id>...
set -euo pipefail

for app_dir in "$@"; do
  app_id=$(basename "$app_dir")
  version=$(awk '$1 == "version:" {print $2; exit}' "$app_dir/project.yaml")
  last=$(git tag --list "$app_id-$version.*" | sed "s/^$app_id-$version\.//" | grep -E '^[0-9]{4}$' | sort -n | tail -n1)
  build=$((10#${last:-0} + 1))
  tag=$(printf '%s-%s.%04d' "$app_id" "$version" "$build")

  rm -rf dist && mkdir dist
  scripts/pack.sh "$app_dir" "$build" dist
  images=$(awk '$1 == "image:" {print "- `" $2 "`"}' "$app_dir/rootfs_common/docker-compose.yaml")
  gh release create "$tag" dist/*.upk --title "$tag" --target "$(git rev-parse HEAD)" \
    --notes "$(printf 'Bundled images:\n\n%s\n\nInstall with App Center → Manual install.' "$images")"
done
