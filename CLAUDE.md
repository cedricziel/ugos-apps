# ugos-apps

Docker-app packages (`.upk`) for UGREEN UGOS Pro NAS devices (NASync series, amd64).

## Commands

- `scripts/pack.sh apps/<app_id> <build> [out]`: bundle the compose images and run `ugcli check` + `ugcli pack`. Needs Docker; works on macOS (arm64) and Linux. ugcli is downloaded to `.cache/` and checked against a pinned SHA-256.
- `scripts/release.sh apps/<app_id>...`: pack and publish a GitHub release (CI does this on merge).
- `shellcheck scripts/*.sh`: lint.

## Layout

- `apps/<app_id>/project.yaml`: UGOS manifest, spec 2.1 (docs: http://developer.ugnas.com/en/doc/tools/project-yaml.html).
- `apps/<app_id>/rootfs_common/docker-compose.yaml` and `icon.png` (256×256). Nothing else may live in `rootfs_common/`.
- Image tars are never committed; `pack.sh` adds them to `rootfs_amd64/images/` in a staging copy.

## Rules

- `version:` in `project.yaml` equals the main image tag and carries `# renovate: image=<ref>` so Renovate bumps both files in one PR.
- Image tags are pinned; `latest`, `privileged`, `cap_add`, host networking and host PID/IPC are rejected by ugcli.
- Compose variables must be declared in `parameters` (or be `TZ`). Unset optional parameters drop their line from the rendered compose file.
- Release tags are `<app_id>-<x.y.z>.<bbbb>`; the build number counts existing releases of that version.
- Installing on a NAS needs a UGREEN developer authorization (`ugdev.sig`) for that device.
