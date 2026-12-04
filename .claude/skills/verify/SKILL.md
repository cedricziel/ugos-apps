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
