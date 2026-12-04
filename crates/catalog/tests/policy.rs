use std::fs;
use std::path::Path;

use ugos_catalog::Entry;

const MANIFEST: &str = r#"spec_version: "2.1"
app_id: com.example.demo
image: ghcr.io/example/demo
support_arch: [amd64]
tag_types: [utility]
is_docker_app: true
port: 30400
open_type: tab
parameters:
  - key: DATA_PATH
    type: path
    i18n:
      en-US: { name: Data, description: Where data lives }
  - key: TOKEN
    type: password
    i18n:
      en-US: { name: Token, description: Secret }
i18n:
  en-US:
    name: Demo
    description: A demo app
    author: Example
"#;

const COMPOSE: &str = r#"services:
  demo:
    image: ghcr.io/example/demo:1.2.3
    ports:
      - 30400:8080
    environment:
      - TZ=${TZ}
      - TOKEN=${TOKEN}
    volumes:
      - ${DATA_PATH}:/data
      - cache:/cache
volumes:
  cache:
"#;

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}

fn write_entry(
    root: &Path,
    id: &str,
    manifest: &str,
    compose: &str,
    icon: &[u8],
) -> std::path::PathBuf {
    let dir = root.join(id);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("app.yaml"), manifest).unwrap();
    fs::write(dir.join("docker-compose.yaml"), compose).unwrap();
    fs::write(dir.join("icon.png"), icon).unwrap();
    dir
}

fn problems(manifest: &str, compose: &str) -> Vec<String> {
    problems_with_icon(manifest, compose, &png(256, 256))
}

fn problems_with_icon(manifest: &str, compose: &str, icon: &[u8]) -> Vec<String> {
    let root = tempfile::tempdir().unwrap();
    let dir = write_entry(root.path(), "com.example.demo", manifest, compose, icon);
    Entry::load(&dir).unwrap().validate()
}

fn assert_flags(problems: &[String], needle: &str) {
    assert!(
        problems.iter().any(|p| p.contains(needle)),
        "expected a problem mentioning {needle:?}, got {problems:#?}"
    );
}

#[test]
fn valid_entry_has_no_problems() {
    assert_eq!(problems(MANIFEST, COMPOSE), Vec::<String>::new());
}

#[test]
fn rejects_unpinned_and_latest_images() {
    assert_flags(
        &problems(MANIFEST, &COMPOSE.replace("demo:1.2.3", "demo:latest")),
        "pinned",
    );
    assert_flags(
        &problems(MANIFEST, &COMPOSE.replace("demo:1.2.3", "demo")),
        "pinned",
    );
}

#[test]
fn rejects_privileged_containers_and_host_namespaces() {
    for extra in [
        "    privileged: true\n",
        "    cap_add: [NET_ADMIN]\n",
        "    network_mode: host\n",
        "    pid: host\n",
        "    ipc: host\n",
        "    devices: [/dev/dri:/dev/dri]\n",
        "    security_opt: [apparmor:unconfined]\n",
    ] {
        let compose = COMPOSE.replace("    ports:\n", &format!("{extra}    ports:\n"));
        let key = extra.trim().split(':').next().unwrap();
        assert_flags(&problems(MANIFEST, &compose), key);
    }
}

#[test]
fn rejects_absolute_host_mounts() {
    let compose = COMPOSE.replace(
        "      - cache:/cache\n",
        "      - /var/run/docker.sock:/var/run/docker.sock\n      - cache:/cache\n",
    );
    assert_flags(&problems(MANIFEST, &compose), "/var/run/docker.sock");
}

#[test]
fn rejects_undeclared_variables() {
    let compose = COMPOSE.replace(
        "      - TOKEN=${TOKEN}\n",
        "      - TOKEN=${TOKEN}\n      - OTHER=${UNDECLARED}\n",
    );
    assert_flags(&problems(MANIFEST, &compose), "UNDECLARED");
}

#[test]
fn requires_the_main_image_to_be_used_by_compose() {
    let manifest = MANIFEST.replace(
        "image: ghcr.io/example/demo",
        "image: ghcr.io/example/other",
    );
    assert_flags(&problems(&manifest, COMPOSE), "ghcr.io/example/other");
    let manifest = MANIFEST.replace("image: ghcr.io/example/demo\n", "");
    assert_flags(&problems(&manifest, COMPOSE), "image");
}

#[test]
fn requires_app_id_to_match_folder_and_format() {
    let manifest = MANIFEST.replace("app_id: com.example.demo", "app_id: com.example.other");
    assert_flags(&problems(&manifest, COMPOSE), "folder");
}

#[test]
fn requires_port_to_be_published() {
    let manifest = MANIFEST.replace("port: 30400", "port: 30401");
    assert_flags(&problems(&manifest, COMPOSE), "30401");
}

#[test]
fn requires_english_text() {
    let manifest = MANIFEST.replace("  en-US:\n    name: Demo", "  de-DE:\n    name: Demo");
    assert_flags(&problems(&manifest, COMPOSE), "en-US");
}

#[test]
fn requires_a_256_pixel_png_icon() {
    assert_flags(
        &problems_with_icon(MANIFEST, COMPOSE, &png(512, 512)),
        "256",
    );
    assert_flags(&problems_with_icon(MANIFEST, COMPOSE, b"not a png"), "PNG");
}

#[test]
fn index_lists_entries_sorted_with_compose_and_icon_names() {
    let root = tempfile::tempdir().unwrap();
    write_entry(
        root.path(),
        "com.example.demo",
        MANIFEST,
        COMPOSE,
        &png(256, 256),
    );
    let other = MANIFEST.replace("com.example.demo", "com.example.alpha");
    write_entry(
        root.path(),
        "com.example.alpha",
        &other,
        COMPOSE,
        &png(256, 256),
    );

    let entries = ugos_catalog::load_all(root.path()).unwrap();
    let index = ugos_catalog::index(&entries);
    let json = serde_json::to_value(&index).unwrap();

    assert_eq!(json["schema"], 1);
    let apps = json["apps"].as_array().unwrap();
    assert_eq!(apps[0]["id"], "com.example.alpha");
    assert_eq!(apps[1]["id"], "com.example.demo");
    assert_eq!(apps[1]["version"], "1.2.3");
    assert_eq!(apps[1]["parameters"][0]["default"], serde_json::Value::Null);
    assert_eq!(apps[1]["icon"], "com.example.demo.png");
    assert_eq!(apps[1]["images"][0], "ghcr.io/example/demo:1.2.3");
    assert_eq!(apps[1]["i18n"]["en-US"]["name"], "Demo");
    assert_eq!(apps[1]["parameters"][1]["type"], "password");
    assert!(apps[1]["compose"].as_str().unwrap().contains("${TOKEN}"));
}

#[test]
fn reports_a_missing_icon_as_a_problem() {
    let root = tempfile::tempdir().unwrap();
    let dir = write_entry(
        root.path(),
        "com.example.demo",
        MANIFEST,
        COMPOSE,
        &png(256, 256),
    );
    fs::remove_file(dir.join("icon.png")).unwrap();
    assert_flags(&Entry::load(&dir).unwrap().validate(), "missing");
}

#[test]
fn rejects_relative_host_mounts() {
    let compose = COMPOSE.replace(
        "      - cache:/cache\n",
        "      - ./config:/config\n      - cache:/cache\n",
    );
    assert_flags(&problems(MANIFEST, &compose), "./config");
}

#[test]
fn version_is_the_main_image_tag_whatever_its_shape() {
    let root = tempfile::tempdir().unwrap();
    let compose = COMPOSE.replace("demo:1.2.3", "demo:4.0.15.2941-ls290");
    let dir = write_entry(
        root.path(),
        "com.example.demo",
        MANIFEST,
        &compose,
        &png(256, 256),
    );
    let entry = Entry::load(&dir).unwrap();
    assert_eq!(entry.validate(), Vec::<String>::new());
    assert_eq!(entry.version().as_deref(), Some("4.0.15.2941-ls290"));
}
