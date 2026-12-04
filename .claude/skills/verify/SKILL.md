---
name: verify
description: Verify changes in ugos-apps before a PR, by running the Rust checks, the catalog policy and a throwaway run of each changed catalog entry. Use before committing or opening a PR in this repo.
---

# Verify

```sh
cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test
shellcheck scripts/*.sh
scripts/validate.sh
scripts/catalog.sh build "$(mktemp -d)"
```

For every changed entry under `catalog/`:

```sh
scripts/test-app.sh <app_id>
```

It renders the entry with throwaway values (random secrets, temp folders, random `127.0.0.1` ports), starts it under a unique compose project, waits for health and an HTTP answer on every published port, prints logs on failure, and always removes containers, volumes and folders. It never touches the NAS, real ports or real data.

Check afterwards that nothing is left: `docker ps -a --filter name=ugos-test` and `docker volume ls | grep ugos-test` should both be empty.

## The catalog app end to end

For changes in `app/`, run the real image against local Docker with a locally built catalog. It uses a loopback port and throwaway data; `--rm -v` and `delete_data` leave nothing behind.

```sh
work=$(mktemp -d); scripts/catalog.sh build "$work/dist"
docker build -q -f app/Dockerfile -t ugos-catalog-app:dev .
docker run -d --name ugos-e2e-catalog -p 127.0.0.1::8080 \
  -v /var/run/docker.sock:/var/run/docker.sock -v "$work/dist:/catalog:ro" \
  -e CATALOG_SOURCE=file:/catalog ugos-catalog-app:dev
base=http://$(docker port ugos-e2e-catalog 8080 | head -1)
curl -s -o /dev/null -w '%{http_code}\n' "$base/api/apps"          # 403 without the admin header
curl -s -H 'Ugreen-User-Type: admin' "$base/api/apps" | jq '.[].id'
# install an entry with test values, check it runs, then uninstall it with delete_data: true
docker rm -fv ugos-e2e-catalog; rm -rf "$work"
```

Installing publishes the entry's real host port (e.g. 30300) on this machine until you uninstall it.
