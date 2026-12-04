# ugos-apps

A catalog of Docker apps for UGREEN UGOS Pro NAS devices (NASync series, amd64), plus the catalog app that installs them.

## Commands

- `cargo run -q -p ugos-catalog -- validate [<app_id>...]`: policy check (all entries by default, cross-entry rules always).
- `cargo run -q -p ugos-catalog -- new <image:tag> [--id <app_id>]`: draft `catalog/<id>/` from the image's ports, volumes and OCI labels.
- `cargo run -q -p ugos-catalog -- render <app_id> [--set K=V]... [--isolated]`: compose file with values filled in; `--isolated` moves ports to random loopback ports.
- `cargo run -q -p ugos-catalog -- build dist`: write `dist/catalog.json` and `dist/<id>.png`.
- `cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test`: Rust checks.
- `scripts/new-app.sh`, `scripts/validate.sh`, `scripts/test-app.sh <id>`: contributor wrappers; `test-app.sh` runs an entry with throwaway values on random loopback ports and cleans up.
- `shellcheck scripts/*.sh`: lint scripts.
- `scripts/pack.sh <ugos-project-dir> <build> [out]`: build a `.upk` with UGREEN's `ugcli` (for the catalog app itself). Needs Docker.

## Layout

- `catalog/<app_id>/`: `app.yaml` (a subset of UGOS `project.yaml`, spec 2.1), `docker-compose.yaml`, `icon.png` (256×256).
- `crates/catalog/`: entry model, policy (`Entry::validate`) and the `catalog.json` index. The catalog app reuses it.
- `app/`: the catalog app (axum). Installs entries as `docker compose` projects `ugos-<id>`; state in `<data>/apps/<id>/` (0600, holds secrets). Every request needs `Ugreen-User-Type: admin` from the UGOS gateway; writes are JSON-only as the CSRF guard. `Runner` abstracts Docker so `app/tests/api.rs` never touches it.
- Releases: `catalog-<YYYYMMDD>.<n>` carries `catalog.json` + icons and is never marked latest.

## Skills

- `add-app`, `update-app`: contributor flows. `verify`: what to run before a PR.

## Rules

- The catalog app controls Docker with root-equivalent rights, so every policy rule in `crates/catalog/src/lib.rs` is a security boundary. Add a test in `crates/catalog/tests/policy.rs` for each rule.
- `version:` in `app.yaml` equals the main image tag and carries `# renovate: image=<ref>`, so Renovate bumps both files in one PR.
- Images are pinned; no `privileged`, `cap_add`, `devices`, `security_opt`, host network/PID/IPC, or absolute host mounts. Host folders only through `type: path` parameters.
- Compose variables must be declared in `parameters` (or be `TZ`). Each entry publishes its own host port, from 30300 up.
- `parameters[].test_value` is a catalog-only extension for smoke tests; it never reaches `catalog.json`.
- docs for the UGOS format: http://developer.ugnas.com/en/doc/tools/project-yaml.html
