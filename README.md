# ugos-apps

A catalog of self-hosted apps for UGREEN NAS devices running UGOS Pro, and a catalog app that installs and updates them with one click.

| App | ID | Source |
| --- | --- | --- |
| Folio | `com.cedricziel.folio` | [cedricziel/folio](https://github.com/cedricziel/folio) |

## How it works

Each app in [`catalog/`](catalog) is a Docker Compose file, a small `app.yaml` with its name, settings and version, and an icon. Every merge publishes the catalog as a `catalog-*` release. The catalog app reads the newest one, installs apps on your NAS and shows when an update is available.

## Check an entry

```sh
cargo run -q -p ugos-catalog -- validate catalog/com.cedricziel.folio
```
