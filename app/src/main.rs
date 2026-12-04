use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use ugos_catalog_app::{AppState, Config, DockerCli, Source, router};

const REFRESH_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// Configuration comes from the environment:
/// - `CATALOG_SOURCE`: `github:<owner>/<repo>` (default `github:cedricziel/ugos-apps`) or `file:<dir>`
/// - `CATALOG_DATA_DIR`: state folder (default `/data`)
/// - `CATALOG_LISTEN`: listen address (default `0.0.0.0:8080`)
/// - `TZ`: time zone passed to apps (default `UTC`)
/// - `CATALOG_INSECURE_NO_AUTH=1`: skip the UGOS admin check, for local development only
#[tokio::main]
async fn main() -> Result<()> {
    let env = |key: &str, default: &str| std::env::var(key).unwrap_or_else(|_| default.into());
    let source = env("CATALOG_SOURCE", "github:cedricziel/ugos-apps");
    let source = match source.split_once(':') {
        Some(("github", repo)) => Source::Github { repo: repo.into() },
        Some(("file", dir)) => Source::File(dir.into()),
        _ => anyhow::bail!("CATALOG_SOURCE must be github:<owner>/<repo> or file:<dir>"),
    };
    let require_admin = env("CATALOG_INSECURE_NO_AUTH", "") != "1";
    if !require_admin {
        eprintln!(
            "warning: CATALOG_INSECURE_NO_AUTH=1, anyone who reaches this port controls Docker"
        );
    }
    let config = Config {
        data_dir: env("CATALOG_DATA_DIR", "/data").into(),
        source,
        tz: env("TZ", "UTC"),
        require_admin,
    };
    let state = AppState::new(config, Arc::new(DockerCli));

    let refresher = state.clone();
    tokio::spawn(async move {
        loop {
            if let Err(e) = refresher.refresh().await {
                eprintln!("catalog refresh failed: {e:#}");
            }
            tokio::time::sleep(REFRESH_EVERY).await;
        }
    });

    let listen = env("CATALOG_LISTEN", "0.0.0.0:8080");
    let listener = tokio::net::TcpListener::bind(&listen)
        .await
        .with_context(|| format!("listening on {listen}"))?;
    eprintln!("catalog app listening on {listen}");
    axum::serve(listener, router(state)).await?;
    Ok(())
}
