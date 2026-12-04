---
name: add-app
description: Add a new app to the ugos-apps catalog, from a container image to an open pull request. Use when asked to add, package or support an app (e.g. "add Uptime Kuma", "package my-image for the NAS").
---

# Add an app to the catalog

Every entry runs on someone's NAS through a catalog app with root-equivalent Docker access. The policy in `crates/catalog` is the safety net, not a substitute for reading what the image does.

## 1. Pick the image

- Prefer the upstream project's official image (its README, `ghcr.io/<org>/...`, or a verified Docker Hub publisher). Note the source repo.
- Pick the newest stable version tag (`1.2.3`, `v1.2.3`, or LinuxServer.io's `4.0.15.2941-ls290`). No `latest`, `main`, nightly or pre-release tags.
- It must have an amd64 build: `docker buildx imagetools inspect <image:tag>`.
- If the app needs a database or a second service, it still fits; add the extra services to the compose file in step 3, pinned too.

## 2. Draft the entry

```sh
scripts/new-app.sh <image:tag> [--id <app_id>]
```

The default ID is derived from the image (`ghcr.io/owner/app` → `io.ghcr.owner.app`). For an app with its own domain, pass `--id` with the reversed domain, e.g. `--id org.jellyfin.jellyfin`. The ID can never change after release.

## 3. Review the draft against upstream docs

Open the upstream install docs and fix `catalog/<id>/`:

- **app.yaml i18n**: `name`, a one-sentence `description` and `author` in `en-US`; add `de-DE` if you can. `official` links to the project homepage.
- **Settings** (`parameters`): everything the app needs before first start, such as admin passwords, public URL and media folders. Types: `password` for secrets, `path` for NAS folders, `string`, `number`. Mark what the app can't start without as `required: true`, and give strings a `test_value` when `test` would be rejected (URLs, e-mail addresses).
- **Compose**: environment variables from the upstream docs, using `${KEY}` for settings. Keep the drafted named volumes for app state; use `type: path` settings for user data that should be visible in File Manager.
- **Never** add `privileged`, `cap_add`, `devices`, host networking, or absolute host paths such as `/var/run/docker.sock`. `validate.sh` rejects them. If an app can't work without them, it doesn't belong in this catalog; say so in the PR or issue.
- `image:` names the main image's repository (without tag); the compose file's tag of that image is the app's version.
- Settings with a sensible value for most users (e.g. `PUID: "1000"`, `PGID: "100"` on UGOS) get a `default`.

## 4. Icon

`catalog/<id>/icon.png`, a 256×256 PNG. Take the official logo from the upstream repo or website and check its license allows use. Resize it:

```sh
sips -z 256 256 logo.png --out catalog/<id>/icon.png        # macOS
magick logo.png -resize 256x256 -background none -gravity center -extent 256x256 catalog/<id>/icon.png
```

## 5. Check and run it

```sh
scripts/validate.sh <id>
scripts/test-app.sh <id>
```

`test-app.sh` must end with `ok <id> answers on port ...`. On failure it prints the container logs; fix the settings or compose file and rerun. It cleans up after itself.

## 6. Open the pull request

Branch `feat/catalog-<short-name>`, one commit `feat(catalog): add <App Name> <version>`, and the PR template's checklist filled in with the outputs of step 5.
