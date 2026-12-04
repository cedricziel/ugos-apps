# Contributing

Thanks for helping grow the catalog. You need Docker, a Rust toolchain (`rustup`) and `jq`.

## Add an app

1. Draft the entry from the app's official image:
   ```sh
   scripts/new-app.sh ghcr.io/owner/app:1.2.3
   ```
2. Edit `catalog/<id>/app.yaml` and `docker-compose.yaml` against the upstream install docs: name and description, settings the app needs (secrets as `password`, NAS folders as `path`), and environment variables.
3. Add the official logo as `catalog/<id>/icon.png`, 256×256.
4. Check and run it:
   ```sh
   scripts/validate.sh <id>
   scripts/test-app.sh <id>
   ```
5. Open a pull request titled `feat(catalog): add <App Name> <version>`.

With Claude Code, ask it to "add <app> to the catalog"; the `add-app` skill walks the same steps.

## Update an app

Renovate opens pull requests for new image versions, and patch updates merge automatically once CI passes. For anything that needs more, such as renamed settings or new required options, follow `.claude/skills/update-app/SKILL.md`.

## What the catalog doesn't accept

The catalog app manages Docker with full rights on the NAS, so entries can't use privileged mode, extra capabilities, devices, host networking or absolute host paths. `scripts/validate.sh` enforces this.

## Request an app instead

Open an issue with the **Request an app** form.
