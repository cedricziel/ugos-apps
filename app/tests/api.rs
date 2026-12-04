use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use ugos_catalog_app::{AppState, BoxFuture, Config, Runner, Source, router};

#[derive(Default)]
struct FakeRunner {
    calls: Mutex<Vec<String>>,
    projects: Mutex<Value>,
}

impl Runner for FakeRunner {
    fn compose<'a>(
        &'a self,
        project: &'a str,
        _file: &'a Path,
        args: &'a [&'a str],
    ) -> BoxFuture<'a, anyhow::Result<String>> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{project} {}", args.join(" ")));
        Box::pin(async { Ok(String::new()) })
    }

    fn list(&self) -> BoxFuture<'_, anyhow::Result<Value>> {
        let projects = self.projects.lock().unwrap().clone();
        Box::pin(async move { Ok(projects) })
    }
}

fn catalog(version: &str) -> Value {
    json!({
        "schema": 1,
        "apps": [{
            "id": "com.example.demo",
            "version": version,
            "port": 30400,
            "tags": ["utility"],
            "icon": "com.example.demo.png",
            "images": [format!("docker.io/example/demo:{version}")],
            "i18n": { "en-US": { "name": "Demo", "description": "A demo app", "author": "Example" } },
            "parameters": [{
                "key": "TOKEN", "type": "password", "required": true, "multi": false,
                "i18n": { "en-US": { "name": "Token", "description": "Secret" } }
            }],
            "source": null,
            "compose": format!("services:\n  demo:\n    image: docker.io/example/demo:{version}\n    ports:\n      - 30400:8080\n    environment:\n      - TZ=${{TZ}}\n      - TOKEN=${{TOKEN}}\n")
        }]
    })
}

struct Harness {
    _dir: tempfile::TempDir,
    data: PathBuf,
    source: PathBuf,
    runner: Arc<FakeRunner>,
    state: AppState,
}

impl Harness {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("catalog.json"), catalog("1.0.0").to_string()).unwrap();
        std::fs::write(source.join("com.example.demo.png"), b"png").unwrap();
        let data = dir.path().join("data");
        let runner = Arc::new(FakeRunner::default());
        let config = Config {
            data_dir: data.clone(),
            source: Source::File(source.clone()),
            tz: "Europe/Berlin".into(),
            require_admin: true,
        };
        let state = AppState::new(config, runner.clone());
        state.refresh().await.unwrap();
        Self {
            _dir: dir,
            data,
            source,
            runner,
            state,
        }
    }

    async fn send(
        &self,
        method: &str,
        uri: &str,
        body: Option<Value>,
        admin: bool,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder().method(method).uri(uri);
        if admin {
            req = req.header("Ugreen-User-Type", "admin");
        }
        let req = match body {
            Some(b) => req
                .header("content-type", "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = router(self.state.clone()).oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    fn calls(&self) -> Vec<String> {
        self.runner.calls.lock().unwrap().clone()
    }
}

#[tokio::test]
async fn rejects_requests_without_an_admin_session() {
    let h = Harness::new().await;
    let (status, _) = h.send("GET", "/api/apps", None, false).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = h.send("GET", "/healthz", None, false).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn lists_catalog_apps_with_install_state() {
    let h = Harness::new().await;
    let (status, body) = h.send("GET", "/api/apps", None, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body[0]["id"], "com.example.demo");
    assert_eq!(body[0]["name"], "Demo");
    assert_eq!(body[0]["installed"], Value::Null);
    assert_eq!(body[0]["parameters"][0]["key"], "TOKEN");
}

#[tokio::test]
async fn install_renders_values_and_starts_the_project() {
    let h = Harness::new().await;
    let (status, body) = h
        .send(
            "POST",
            "/api/apps/com.example.demo/install",
            Some(json!({ "values": { "TOKEN": "s3cret" } })),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        h.calls(),
        vec!["ugos-com-example-demo up -d --remove-orphans"]
    );

    let compose =
        std::fs::read_to_string(h.data.join("apps/com.example.demo/compose.yaml")).unwrap();
    assert!(
        compose.contains("TOKEN=s3cret") && compose.contains("TZ=Europe/Berlin"),
        "{compose}"
    );

    let (_, body) = h.send("GET", "/api/apps", None, true).await;
    assert_eq!(body[0]["installed"]["version"], "1.0.0");
    assert_eq!(body[0]["update_available"], false);
}

#[cfg(unix)]
#[tokio::test]
async fn stored_settings_are_private_to_the_app() {
    use std::os::unix::fs::PermissionsExt;
    let h = Harness::new().await;
    h.send(
        "POST",
        "/api/apps/com.example.demo/install",
        Some(json!({ "values": { "TOKEN": "s3cret" } })),
        true,
    )
    .await;
    for file in ["state.json", "compose.yaml"] {
        let mode = std::fs::metadata(h.data.join("apps/com.example.demo").join(file))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "{file} is readable by others: {mode:o}");
    }
}

#[tokio::test]
async fn install_without_required_settings_fails_before_touching_docker() {
    let h = Harness::new().await;
    let (status, body) = h
        .send(
            "POST",
            "/api/apps/com.example.demo/install",
            Some(json!({ "values": {} })),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("TOKEN"));
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn unknown_apps_are_not_found() {
    let h = Harness::new().await;
    let (status, _) = h
        .send(
            "POST",
            "/api/apps/..%2F..%2Fetc/install",
            Some(json!({ "values": {} })),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn writes_require_a_json_body() {
    let h = Harness::new().await;
    let req = Request::builder()
        .method("POST")
        .uri("/api/apps/com.example.demo/install")
        .header("Ugreen-User-Type", "admin")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from("values=x"))
        .unwrap();
    let res = router(h.state.clone()).oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert!(h.calls().is_empty());
}

#[tokio::test]
async fn update_keeps_settings_and_moves_to_the_new_version() {
    let h = Harness::new().await;
    h.send(
        "POST",
        "/api/apps/com.example.demo/install",
        Some(json!({ "values": { "TOKEN": "s3cret" } })),
        true,
    )
    .await;
    std::fs::write(h.source.join("catalog.json"), catalog("1.1.0").to_string()).unwrap();
    let (status, _) = h
        .send("POST", "/api/catalog/refresh", Some(json!({})), true)
        .await;
    assert_eq!(status, StatusCode::OK);

    let (_, body) = h.send("GET", "/api/apps", None, true).await;
    assert_eq!(body[0]["update_available"], true);

    let (status, body) = h
        .send(
            "POST",
            "/api/apps/com.example.demo/update",
            Some(json!({ "values": {} })),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let compose =
        std::fs::read_to_string(h.data.join("apps/com.example.demo/compose.yaml")).unwrap();
    assert!(
        compose.contains("demo:1.1.0") && compose.contains("TOKEN=s3cret"),
        "{compose}"
    );
    assert_eq!(
        &h.calls()[1..],
        [
            "ugos-com-example-demo pull",
            "ugos-com-example-demo up -d --remove-orphans"
        ]
    );

    let (_, body) = h.send("GET", "/api/apps", None, true).await;
    assert_eq!(body[0]["installed"]["version"], "1.1.0");
}

#[tokio::test]
async fn uninstall_keeps_data_unless_asked() {
    let h = Harness::new().await;
    h.send(
        "POST",
        "/api/apps/com.example.demo/install",
        Some(json!({ "values": { "TOKEN": "s3cret" } })),
        true,
    )
    .await;
    let (status, _) = h
        .send(
            "POST",
            "/api/apps/com.example.demo/uninstall",
            Some(json!({ "delete_data": false })),
            true,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(h.calls().last().unwrap(), "ugos-com-example-demo down");
    assert!(!h.data.join("apps/com.example.demo").exists());

    h.send(
        "POST",
        "/api/apps/com.example.demo/install",
        Some(json!({ "values": { "TOKEN": "s3cret" } })),
        true,
    )
    .await;
    h.send(
        "POST",
        "/api/apps/com.example.demo/uninstall",
        Some(json!({ "delete_data": true })),
        true,
    )
    .await;
    assert_eq!(h.calls().last().unwrap(), "ugos-com-example-demo down -v");
}

#[tokio::test]
async fn reports_running_state_from_docker() {
    let h = Harness::new().await;
    h.send(
        "POST",
        "/api/apps/com.example.demo/install",
        Some(json!({ "values": { "TOKEN": "s3cret" } })),
        true,
    )
    .await;
    *h.runner.projects.lock().unwrap() =
        json!([{ "Name": "ugos-com-example-demo", "Status": "running(1)" }]);
    let (_, body) = h.send("GET", "/api/apps", None, true).await;
    assert_eq!(body[0]["installed"]["status"], "running(1)");
}

#[tokio::test]
async fn serves_the_ui_page() {
    let h = Harness::new().await;
    let req = Request::builder().uri("/").body(Body::empty()).unwrap();
    let res = router(h.state.clone()).oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&body).contains("<title>App Catalog</title>"));
}
