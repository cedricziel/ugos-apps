# ugos-apps

App packages for UGREEN NAS devices running UGOS Pro. Each app wraps a container image as a native UGOS app with its own icon, install dialog and updates.

| App | Package ID | Source |
| --- | --- | --- |
| Folio | `com.cedricziel.folio` | [cedricziel/folio](https://github.com/cedricziel/folio) |

## Install an app

1. Get a developer authorization for your NAS from UGREEN, rename it to `ugdev.sig`, upload it to the admin user's Personal Folder and click **Authorize** in App Center → Settings → App Development Settings.
2. Download the `.upk` from [Releases](../../releases).
3. In App Center, choose **Manual install** and select the file.

To update, install the newer `.upk` the same way.

## Build locally

```sh
scripts/pack.sh apps/com.cedricziel.folio 1
```

The package lands in `dist/`. You need Docker; the script fetches UGREEN's `ugcli` itself.
