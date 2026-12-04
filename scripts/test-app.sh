#!/usr/bin/env bash
# Start a catalog entry with throwaway values on random loopback ports, wait until every
# published port answers HTTP, then remove its containers, volumes and folders.
# Usage: scripts/test-app.sh <app_id> [timeout-seconds]
set -euo pipefail

id=${1:?app id}
timeout=${2:-180}
here=$(dirname "$0")
tmp=${TMPDIR:-/tmp}
work=$(mktemp -d "${tmp%/}/ugos-test.XXXXXX")
project="ugos-test-$(echo "$id" | tr -c 'a-z0-9\n' '-')-$$"
compose=(docker compose -p "$project" -f "$work/compose.yaml")

cleanup() {
  "${compose[@]}" down -v --remove-orphans >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

"$here/catalog.sh" render "$id" --test "$work/paths" > "$work/compose.yaml"
{ grep -oE "$work/paths/[A-Za-z0-9_]+" "$work/compose.yaml" || true; } | sort -u | while read -r dir; do
  mkdir -p "$dir" && chmod 0777 "$dir"
done

echo "starting $id as project $project"
if ! "${compose[@]}" up -d --wait --wait-timeout "$timeout"; then
  "${compose[@]}" logs --tail 50
  echo "FAIL  $id did not become healthy" >&2
  exit 1
fi

ports=$("${compose[@]}" ps --format json | jq -r 'select(.Publishers != null) | .Publishers[] | select(.PublishedPort > 0) | .PublishedPort' | sort -u)
deadline=$((SECONDS + timeout))
for port in $ports; do
  until code=$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/") && [ "$code" != 000 ]; do
    if [ $SECONDS -ge $deadline ]; then
      "${compose[@]}" logs --tail 50
      echo "FAIL  $id: nothing answers on port $port" >&2
      exit 1
    fi
    sleep 2
  done
  echo "ok    $id answers on port $port (HTTP $code)"
done
