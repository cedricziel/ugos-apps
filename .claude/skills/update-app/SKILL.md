---
name: update-app
description: Update an existing ugos-apps catalog entry to a new upstream version, including breaking changes Renovate can't handle. Use when a Renovate PR fails its smoke test, when asked to "update <app>", or to change an entry's settings.
---

# Update a catalog entry

Renovate opens a PR for each new image tag and bumps `docker-compose.yaml` and `app.yaml` together. Patch updates merge on their own when CI is green. This skill covers the rest.

1. **Read the upstream release notes** for every version between the current and the target tag. Look for renamed or removed environment variables, new required settings, changed ports or volume paths, and database migrations that can't be skipped.
2. **Bump the version**, if Renovate hasn't: the image tag in `docker-compose.yaml` and `version:` in `app.yaml` (same number, no `v`). Bump extra services (databases) only when upstream requires it; a major database version bump needs a documented migration and is usually out of scope.
3. **Apply breaking changes** to the compose file and `parameters`. A new required setting breaks existing installs that lack it, so mention it in the PR so the catalog app can ask for it.
4. **Check and run it**:
   ```sh
   scripts/validate.sh <id>
   scripts/test-app.sh <id>
   ```
5. **PR**: `fix(catalog): update <App Name> to <version>`, or `feat(catalog): ...` when it adds settings. Link the release notes and list any breaking changes.

Never pin to an older version to dodge a failing test without saying so in the PR.
