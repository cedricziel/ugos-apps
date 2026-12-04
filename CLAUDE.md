# ugos-apps

A catalog of Docker apps for UGREEN UGOS Pro NAS devices (NASync series, amd64), plus the catalog app that installs them.

## Commands

- `cargo run -q -p ugos-catalog -- validate [catalog/<id>]`: policy check for catalog entries (all if no path).
- `cargo run -q -p ugos-catalog -- build catalog dist`: write `dist/catalog.json` and `dist/<id>.png`.
- `cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test`: Rust checks.
- `shellcheck scripts/*.sh`: lint scripts.
- `scripts/pack.sh <ugos-project-dir> <build> [out]`: build a `.upk` with UGREEN's `ugcli` (for the catalog app itself). Needs Docker.

## Layout

- `catalog/<app_id>/`: `app.yaml` (a subset of UGOS `project.yaml`, spec 2.1), `docker-compose.yaml`, `icon.png` (256×256).
- `crates/catalog/`: entry model, policy (`Entry::validate`) and the `catalog.json` index. The catalog app reuses it.
- Releases: `catalog-<YYYYMMDD>.<n>` carries `catalog.json` + icons and is never marked latest.

## Rules

- The catalog app controls Docker with root-equivalent rights, so every policy rule in `crates/catalog/src/lib.rs` is a security boundary. Add a test in `crates/catalog/tests/policy.rs` for each rule.
- `version:` in `app.yaml` equals the main image tag and carries `# renovate: image=<ref>`, so Renovate bumps both files in one PR.
- Images are pinned; no `privileged`, `cap_add`, `devices`, `security_opt`, host network/PID/IPC, or absolute host mounts. Host folders only through `type: path` parameters.
- Compose variables must be declared in `parameters` (or be `TZ`).
- docs for the UGOS format: http://developer.ugnas.com/en/doc/tools/project-yaml.html
