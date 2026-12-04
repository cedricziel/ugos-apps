#!/usr/bin/env bash
# Build one app folder into a .upk: bundle its images, then run ugcli check + pack.
# Usage: scripts/pack.sh apps/<app_id> <build-number> [out-dir]
set -euo pipefail

app_dir=${1:?app dir}
build=${2:?build number}
out=${3:-dist}

ugcli_version=1.1.0.31
debian_image=debian:12@sha256:1d04200c2ece1d4d75a2a6f8e11ebce7d86a2ae28b34bb2c9cbb3ee9f4953e75

root=$(cd "$(dirname "$0")/.." && pwd)
cache="$root/.cache"
mkdir -p "$cache" "$out"

case "$(docker version --format '{{.Server.Arch}}')" in
  amd64|x86_64) arch=amd64 sha=1156e7d5a980cfad4bd6f3bc08f09fd14918f2ae8a7e6632e8e052d24a87b3b6 ;;
  arm64|aarch64) arch=arm64 sha=fecbbc0c78c121900061b1075d3558ea098162688a567db27fc572cc59734274 ;;
  *) echo "unsupported docker arch" >&2; exit 1 ;;
esac
ugcli="$cache/ugcli-$ugcli_version-linux-$arch"
if [ ! -x "$ugcli" ]; then
  curl -fsSL --retry 5 --retry-all-errors --connect-timeout 30 -o "$ugcli.tmp" "https://osswaf.ugnas.com/pro/ugcli/download/ugcli-v$ugcli_version-linux-$arch"
  echo "$sha  $ugcli.tmp" | sha256sum -c - >/dev/null 2>&1 || echo "$sha  $ugcli.tmp" | shasum -a 256 -c - >/dev/null
  chmod 0755 "$ugcli.tmp" && mv "$ugcli.tmp" "$ugcli"
fi

stage="$cache/stage/$(basename "$app_dir")"
rm -rf "$stage" && mkdir -p "$stage"
cp -R "$app_dir/." "$stage/"
mkdir -p "$stage/rootfs_amd64/images"

images=$(awk '$1 == "image:" {print $2}' "$stage/rootfs_common/docker-compose.yaml" | sort -u)
for image in $images; do
  docker pull -q --platform linux/amd64 "$image" >/dev/null
  docker save --platform linux/amd64 -o "$stage/rootfs_amd64/images/$(echo "$image" | tr '/:@' '___').tar" "$image"
done

docker run --rm --network none --user "$(id -u):$(id -g)" \
  -v "$stage:/w" -v "$ugcli:/usr/local/bin/ugcli:ro" -w /w "$debian_image" \
  sh -c "ugcli check && ugcli pack --build $build --arch amd64 --product-series nasync"

cp "$stage"/build_dir/pkgs/upk/*.upk "$out/"
for f in "$stage"/build_dir/pkgs/upk/*.upk; do basename "$f"; done
