//! The catalog app: lists catalog entries and installs, updates and removes them
//! as `docker compose` projects on the NAS.
//!
//! It controls Docker with root-equivalent rights, so every request must come
//! through the UGOS gateway from an administrator (`Ugreen-User-Type: admin`),
//! and every write must be a JSON request, which other websites cannot forge
//! without a CORS preflight this app never answers.

use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::{Mutex, RwLock};
use ugos_catalog::{Index, IndexApp, render_compose};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Runs `docker compose`; a trait so tests never touch Docker.
pub trait Runner: Send + Sync {
    /// `docker compose -p <project> -f <file> <args...>`, returning its output.
    fn compose<'a>(
        &'a self,
        project: &'a str,
        file: &'a Path,
        args: &'a [&'a str],
    ) -> BoxFuture<'a, Result<String>>;

    /// `docker compose ls --all --format json`.
    fn list(&self) -> BoxFuture<'_, Result<Value>>;
}

pub struct DockerCli;

impl Runner for DockerCli {
    fn compose<'a>(
        &'a self,
        project: &'a str,
        file: &'a Path,
        args: &'a [&'a str],
    ) -> BoxFuture<'a, Result<String>> {
        Box::pin(async move {
            let file = file.to_string_lossy();
            let mut all = vec!["compose", "-p", project, "-f", &file];
            all.extend_from_slice(args);
            docker(&all).await
        })
    }

    fn list(&self) -> BoxFuture<'_, Result<Value>> {
        Box::pin(async {
            let out = docker(&["compose", "ls", "--all", "--format", "json"]).await?;
            Ok(serde_json::from_str(&out)?)
        })
    }
}

async fn docker(args: &[&str]) -> Result<String> {
    let out = tokio::process::Command::new("docker")
        .args(args)
        .output()
        .await
        .context("running docker")?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        bail!("docker {} failed: {}", args.join(" "), text.trim());
    }
    Ok(text)
}

/// Where the catalog comes from.
pub enum Source {
    /// A folder with `catalog.json` and icons, e.g. `dist/` from `catalog build`.
    File(PathBuf),
    /// The newest `catalog-*` release of a GitHub repository (`owner/name`).
    Github { repo: String },
}

pub struct Config {
    pub data_dir: PathBuf,
    pub source: Source,
    /// Time zone handed to apps as `TZ`.
    pub tz: String,
    /// Only for local development: `false` skips the UGOS admin check.
    pub require_admin: bool,
}

#[derive(Clone)]
pub struct AppState(Arc<Inner>);

struct Inner {
    config: Config,
    runner: Arc<dyn Runner>,
    catalog: RwLock<Option<Index>>,
    /// One install, update or removal at a time.
    ops: Mutex<()>,
    http: reqwest::Client,
}

#[derive(Serialize, Deserialize)]
struct Installed {
    version: String,
    values: BTreeMap<String, String>,
}

impl AppState {
    pub fn new(config: Config, runner: Arc<dyn Runner>) -> Self {
        let http = reqwest::Client::builder()
            .user_agent("ugos-catalog-app")
            .build()
            .expect("http client");
        let cached = std::fs::read(config.data_dir.join("catalog/catalog.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        Self(Arc::new(Inner {
            config,
            runner,
            catalog: RwLock::new(cached),
            ops: Mutex::new(()),
            http,
        }))
    }

    /// Fetch the newest catalog and icons into `<data>/catalog/`.
    pub async fn refresh(&self) -> Result<()> {
        let dir = self.0.config.data_dir.join("catalog");
        let staging = self.0.config.data_dir.join("catalog.new");
        let _ = tokio::fs::remove_dir_all(&staging).await;
        tokio::fs::create_dir_all(&staging).await?;
        match &self.0.config.source {
            Source::File(src) => {
                let mut entries = tokio::fs::read_dir(src).await?;
                while let Some(e) = entries.next_entry().await? {
                    tokio::fs::copy(e.path(), staging.join(e.file_name())).await?;
                }
            }
            Source::Github { repo } => self.download_release(repo, &staging).await?,
        }
        let index: Index =
            serde_json::from_slice(&tokio::fs::read(staging.join("catalog.json")).await?)
                .context("parsing catalog.json")?;
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::rename(&staging, &dir).await?;
        *self.0.catalog.write().await = Some(index);
        Ok(())
    }

    async fn download_release(&self, repo: &str, into: &Path) -> Result<()> {
        let releases: Vec<Value> = self
            .0
            .http
            .get(format!(
                "https://api.github.com/repos/{repo}/releases?per_page=30"
            ))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let release = releases
            .iter()
            .filter(|r| r["draft"] == false)
            .find(|r| {
                r["tag_name"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("catalog-"))
            })
            .context("no catalog-* release found")?;
        for asset in release["assets"].as_array().into_iter().flatten() {
            let (Some(name), Some(url)) = (
                asset["name"].as_str(),
                asset["browser_download_url"].as_str(),
            ) else {
                continue;
            };
            if name.contains('/') || name.starts_with('.') {
                continue;
            }
            let bytes = self
                .0
                .http
                .get(url)
                .send()
                .await?
                .error_for_status()?
                .bytes()
                .await?;
            tokio::fs::write(into.join(name), bytes).await?;
        }
        Ok(())
    }

    fn app_dir(&self, id: &str) -> PathBuf {
        self.0.config.data_dir.join("apps").join(id)
    }

    async fn catalog_app(&self, id: &str) -> Result<IndexApp, ApiError> {
        self.0
            .catalog
            .read()
            .await
            .as_ref()
            .and_then(|c| c.apps.iter().find(|a| a.id == id).cloned())
            .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, format!("no app {id} in the catalog")))
    }

    async fn installed(&self, id: &str) -> Option<Installed> {
        let bytes = tokio::fs::read(self.app_dir(id).join("state.json"))
            .await
            .ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Render `app` with `values` and write compose file and state, both private to this user.
    async fn write_project(
        &self,
        app: &IndexApp,
        mut values: BTreeMap<String, String>,
    ) -> Result<PathBuf, ApiError> {
        values.insert("TZ".into(), self.0.config.tz.clone());
        let compose = render_compose(&app.parameters, &app.compose, &values, false)
            .map_err(|e| ApiError(StatusCode::BAD_REQUEST, e.to_string()))?;
        let dir = self.app_dir(&app.id);
        let state = Installed {
            version: app.version.clone(),
            values,
        };
        let file = dir.join("compose.yaml");
        write_private(
            &dir,
            "state.json",
            &serde_json::to_vec_pretty(&state).map_err(ApiError::internal)?,
        )
        .await?;
        write_private(&dir, "compose.yaml", compose.as_bytes()).await?;
        Ok(file)
    }
}

async fn write_private(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), ApiError> {
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(ApiError::internal)?;
    let path = dir.join(name);
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600);
    use tokio::io::AsyncWriteExt;
    let mut file = options.open(&path).await.map_err(ApiError::internal)?;
    file.write_all(bytes).await.map_err(ApiError::internal)?;
    // tokio buffers writes; without flush the file can still be empty when docker reads it.
    file.flush().await.map_err(ApiError::internal)?;
    Ok(())
}

/// `com.example.app` → `ugos-com-example-app`.
fn project(id: &str) -> String {
    format!("ugos-{}", id.replace(['.', '_'], "-"))
}

pub struct ApiError(StatusCode, String);

impl ApiError {
    fn internal(e: impl std::fmt::Display) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/api/apps", get(list_apps))
        .route("/api/apps/{id}/install", post(install))
        .route("/api/apps/{id}/update", post(update))
        .route("/api/apps/{id}/uninstall", post(uninstall))
        .route("/api/catalog/refresh", post(refresh))
        .route("/api/icons/{file}", get(icon))
        .route_layer(middleware::from_fn_with_state(state.clone(), require_admin));
    Router::new()
        .route(
            "/",
            get(|| async { axum::response::Html(include_str!("index.html")) }),
        )
        .route("/healthz", get(|| async { "ok" }))
        .merge(api)
        .with_state(state)
}

async fn require_admin(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let admin = req
        .headers()
        .get("Ugreen-User-Type")
        .is_some_and(|v| v == "admin");
    if state.0.config.require_admin && !admin {
        return ApiError(
            StatusCode::FORBIDDEN,
            "open the catalog from the UGOS desktop as an administrator".into(),
        )
        .into_response();
    }
    next.run(req).await
}

async fn list_apps(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let catalog = state.0.catalog.read().await;
    let Some(catalog) = catalog.as_ref() else {
        return Ok(Json(json!([])));
    };
    let statuses: BTreeMap<String, String> = state
        .0
        .runner
        .list()
        .await
        .unwrap_or(Value::Null)
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some((
                p["Name"].as_str()?.to_owned(),
                p["Status"].as_str()?.to_owned(),
            ))
        })
        .collect();

    let mut apps = Vec::new();
    for app in &catalog.apps {
        let text = app.i18n.get("en-US").cloned().unwrap_or_default();
        let installed = state.installed(&app.id).await;
        apps.push(json!({
            "id": app.id,
            "name": text.name,
            "description": text.description,
            "i18n": app.i18n,
            "version": app.version,
            "port": app.port,
            "tags": app.tags,
            "source": app.source,
            "icon": format!("api/icons/{}", app.icon),
            "parameters": app.parameters,
            "update_available": installed.as_ref().is_some_and(|i| i.version != app.version),
            "installed": installed.map(|i| json!({
                "version": i.version,
                "status": statuses.get(&project(&app.id)).cloned().unwrap_or_else(|| "stopped".into()),
            })),
        }));
    }
    Ok(Json(Value::Array(apps)))
}

#[derive(Deserialize)]
struct ValuesBody {
    #[serde(default)]
    values: BTreeMap<String, String>,
}

async fn install(
    State(state): State<AppState>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<ValuesBody>,
) -> Result<Json<Value>, ApiError> {
    let app = state.catalog_app(&id).await?;
    let _op = state.0.ops.lock().await;
    if state.installed(&id).await.is_some() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            format!("{id} is already installed"),
        ));
    }
    let file = state.write_project(&app, body.values).await?;
    if let Err(e) = state
        .0
        .runner
        .compose(&project(&id), &file, &["up", "-d", "--remove-orphans"])
        .await
    {
        let _ = state
            .0
            .runner
            .compose(&project(&id), &file, &["down"])
            .await;
        let _ = tokio::fs::remove_dir_all(state.app_dir(&id)).await;
        return Err(ApiError::internal(e));
    }
    Ok(Json(json!({ "installed": app.version })))
}

async fn update(
    State(state): State<AppState>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<ValuesBody>,
) -> Result<Json<Value>, ApiError> {
    let app = state.catalog_app(&id).await?;
    let _op = state.0.ops.lock().await;
    let Some(current) = state.installed(&id).await else {
        return Err(ApiError(
            StatusCode::CONFLICT,
            format!("{id} is not installed"),
        ));
    };
    let mut values = current.values;
    values.extend(body.values);
    let file = state.write_project(&app, values).await?;
    let project = project(&id);
    for args in [&["pull"][..], &["up", "-d", "--remove-orphans"][..]] {
        state
            .0
            .runner
            .compose(&project, &file, args)
            .await
            .map_err(ApiError::internal)?;
    }
    Ok(Json(json!({ "installed": app.version })))
}

#[derive(Deserialize)]
struct UninstallBody {
    #[serde(default)]
    delete_data: bool,
}

async fn uninstall(
    State(state): State<AppState>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<UninstallBody>,
) -> Result<Json<Value>, ApiError> {
    state.catalog_app(&id).await?;
    let _op = state.0.ops.lock().await;
    if state.installed(&id).await.is_none() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            format!("{id} is not installed"),
        ));
    }
    let file = state.app_dir(&id).join("compose.yaml");
    let args: &[&str] = if body.delete_data {
        &["down", "-v"]
    } else {
        &["down"]
    };
    state
        .0
        .runner
        .compose(&project(&id), &file, args)
        .await
        .map_err(ApiError::internal)?;
    tokio::fs::remove_dir_all(state.app_dir(&id))
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({ "uninstalled": id })))
}

async fn refresh(
    State(state): State<AppState>,
    Json(_): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    state.refresh().await.map_err(ApiError::internal)?;
    Ok(Json(json!({ "refreshed": true })))
}

async fn icon(
    State(state): State<AppState>,
    UrlPath(file): UrlPath<String>,
) -> Result<Response, ApiError> {
    let known = state
        .0
        .catalog
        .read()
        .await
        .as_ref()
        .is_some_and(|c| c.apps.iter().any(|a| a.icon == file));
    if !known {
        return Err(ApiError(StatusCode::NOT_FOUND, "no such icon".into()));
    }
    let bytes = tokio::fs::read(state.0.config.data_dir.join("catalog").join(&file))
        .await
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "no such icon".into()))?;
    Ok(([(header::CONTENT_TYPE, "image/png")], bytes).into_response())
}
