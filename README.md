# ugos-apps

A catalog of self-hosted apps for UGREEN NAS devices running UGOS Pro, and a catalog app that installs and updates them with one click.

| App | ID | Source |
| --- | --- | --- |
| Folio | `com.cedricziel.folio` | [cedricziel/folio](https://github.com/cedricziel/folio) |
| Jellyfin | `org.jellyfin.jellyfin` | [jellyfin/jellyfin](https://github.com/jellyfin/jellyfin) |
| Lidarr | `org.linuxserver.lidarr` | [Lidarr/Lidarr](https://github.com/Lidarr/Lidarr) |
| Prowlarr | `org.linuxserver.prowlarr` | [Prowlarr/Prowlarr](https://github.com/Prowlarr/Prowlarr) |
| Radarr | `org.linuxserver.radarr` | [Radarr/Radarr](https://github.com/Radarr/Radarr) |
| SABnzbd | `org.linuxserver.sabnzbd` | [sabnzbd/sabnzbd](https://github.com/sabnzbd/sabnzbd) |
| Sonarr | `org.linuxserver.sonarr` | [Sonarr/Sonarr](https://github.com/Sonarr/Sonarr) |

The media apps share one folder (default `/volume1/media`), mounted at `/data`, so downloads move into the libraries as instant hardlinks. Point the apps at each other by the NAS address and the port shown in the catalog.

## How it works

Each app in [`catalog/`](catalog) is a Docker Compose file, a small `app.yaml` with its name, settings and version, and an icon. Every merge publishes the catalog as a `catalog-*` release. The catalog app reads the newest one, installs apps on your NAS and shows when an update is available.

## Install the catalog app

1. Get a developer authorization for your NAS from UGREEN, rename it to `ugdev.sig`, upload it to the admin user's Personal Folder and click **Authorize** in App Center → Settings → App Development Settings.
2. Download the `.upk` from the newest `app-v*` [release](../../releases).
3. In App Center, choose **Manual install** and select it. Updates to the catalog app arrive the same way; apps inside it update with one click.

See [CONTRIBUTING.md](CONTRIBUTING.md) to add or update apps.

## Check an entry

```sh
cargo run -q -p ugos-catalog -- validate catalog/com.cedricziel.folio
```
