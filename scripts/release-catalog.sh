#!/usr/bin/env bash
# Publish the built catalog (catalog.json + icons) as release catalog-<YYYYMMDD>.<n>.
# Catalog releases never become the repo's "latest" release; that stays the catalog app.
# Usage: scripts/release-catalog.sh <dist-dir>
set -euo pipefail

dist=${1:?dist dir}
day=$(date -u +%Y%m%d)
last=$(git tag --list "catalog-$day.*" | sed "s/^catalog-$day\.//" | sort -n | tail -n1)
tag="catalog-$day.$((${last:-0} + 1))"

gh release create "$tag" "$dist"/* --title "$tag" --latest=false \
  --target "$(git rev-parse HEAD)" --notes "Catalog index built from $(git rev-parse --short HEAD)."
