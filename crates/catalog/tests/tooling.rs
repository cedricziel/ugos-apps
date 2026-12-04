use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use serde_json::json;
use ugos_catalog::scaffold::{ImageInfo, free_port, scaffold};
use ugos_catalog::{Entry, render, validate_all};

fn png_256() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend(256u32.to_be_bytes());
    bytes.extend(256u32.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}

fn inspect() -> serde_json::Value {
    json!([{
        "Config": {
            "ExposedPorts": { "3001/tcp": {}, "9000/udp": {} },
            "Volumes": { "/app/data": {} },
            "User": "1000",
            "Labels": {
                "org.opencontainers.image.title": "Uptime Kuma",
                "org.opencontainers.image.description": "A self-hosted monitoring tool",
                "org.opencontainers.image.source": "https://github.com/louislam/uptime-kuma",
                "org.opencontainers.image.licenses": "MIT",
                "org.opencontainers.image.authors": "Louis Lam"
            }
        }
    }])
}

fn write(dir: &std::path::Path, app_yaml: &str, compose: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("app.yaml"), app_yaml).unwrap();
    fs::write(dir.join("docker-compose.yaml"), compose).unwrap();
    fs::write(dir.join("icon.png"), png_256()).unwrap();
}

#[test]
fn reads_ports_volumes_and_labels_from_docker_inspect() {
    let info = ImageInfo::from_inspect(&inspect()).unwrap();
    assert_eq!(info.tcp_ports, vec![3001]);
    assert_eq!(info.volumes, vec!["/app/data".to_string()]);
    assert_eq!(
        info.label("org.opencontainers.image.title"),
        Some("Uptime Kuma")
    );
}

#[test]
fn scaffolded_entry_passes_the_policy() {
    let info = ImageInfo::from_inspect(&inspect()).unwrap();
    let files = scaffold(
        "io.github.louislam.uptimekuma",
        "docker.io/louislam/uptime-kuma:v1.23.16",
        &info,
        30310,
    );

    assert!(
        files
            .app_yaml
            .contains("image: docker.io/louislam/uptime-kuma\n")
    );
    assert!(
        files
            .compose
            .contains("image: docker.io/louislam/uptime-kuma:v1.23.16")
    );
    assert!(files.compose.contains("30310:3001"));
    assert!(files.app_yaml.contains(r#"name: "Uptime Kuma""#));

    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("io.github.louislam.uptimekuma");
    write(&dir, &files.app_yaml, &files.compose);
    assert_eq!(Entry::load(&dir).unwrap().validate(), Vec::<String>::new());
}

#[test]
fn picks_the_first_unused_port_from_30300() {
    assert_eq!(free_port(&BTreeSet::new()), 30300);
    assert_eq!(free_port(&BTreeSet::from([30300, 30301, 30303])), 30302);
}

#[test]
fn flags_two_entries_with_the_same_port() {
    let info = ImageInfo::from_inspect(&inspect()).unwrap();
    let root = tempfile::tempdir().unwrap();
    for id in ["com.example.one", "com.example.two"] {
        let files = scaffold(id, "docker.io/example/app:1.0.0", &info, 30300);
        write(&root.path().join(id), &files.app_yaml, &files.compose);
    }
    let entries = ugos_catalog::load_all(root.path()).unwrap();
    let problems = validate_all(&entries);
    assert!(
        problems
            .iter()
            .any(|p| p.contains("30300") && p.contains("com.example.one")),
        "{problems:#?}"
    );
}

#[test]
fn render_fills_in_values_and_requires_required_parameters() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("com.example.demo");
    let app_yaml = r#"app_id: com.example.demo
image: docker.io/example/demo
port: 30300
parameters:
  - key: TOKEN
    type: password
    required: true
    i18n: { en-US: { name: Token, description: Secret } }
i18n: { en-US: { name: Demo, description: Demo app, author: Example } }
"#;
    let compose = "services:\n  demo:\n    image: docker.io/example/demo:1.0.0\n    ports:\n      - 30300:8080\n    environment:\n      - TZ=${TZ}\n      - TOKEN=${TOKEN}\n";
    write(&dir, app_yaml, compose);
    let entry = Entry::load(&dir).unwrap();

    let mut values = BTreeMap::from([("TZ".to_string(), "UTC".to_string())]);
    let err = render(&entry, &values, false).unwrap_err().to_string();
    assert!(err.contains("TOKEN"), "{err}");

    values.insert("TOKEN".into(), "s3cret".into());
    let rendered = render(&entry, &values, false).unwrap();
    assert!(
        rendered.contains("TOKEN=s3cret")
            && rendered.contains("TZ=UTC")
            && rendered.contains("30300:8080")
    );

    let isolated = render(&entry, &values, true).unwrap();
    assert!(
        isolated.contains("127.0.0.1::8080") && !isolated.contains("30300"),
        "{isolated}"
    );
}

#[test]
fn test_values_cover_every_parameter_type() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("com.example.demo");
    let app_yaml = r#"app_id: com.example.demo
image: docker.io/example/demo
parameters:
  - { key: SECRET, type: password, required: true, min_length: 16, i18n: { en-US: { name: S, description: S } } }
  - { key: DATA, type: path, required: true, i18n: { en-US: { name: D, description: D } } }
  - { key: COUNT, type: number, i18n: { en-US: { name: C, description: C } } }
  - { key: NAME, type: string, i18n: { en-US: { name: N, description: N } } }
  - { key: URL, type: string, test_value: "http://localhost:8080", i18n: { en-US: { name: U, description: U } } }
  - { key: PUID, type: number, default: "1000", i18n: { en-US: { name: P, description: P } } }
  - { key: MEDIA, type: path, default: "/volume1/media", i18n: { en-US: { name: M, description: M } } }
i18n: { en-US: { name: Demo, description: Demo app, author: Example } }
"#;
    write(&dir, app_yaml, "services: {}\n");
    let entry = Entry::load(&dir).unwrap();

    let values = ugos_catalog::test_values(&entry, std::path::Path::new("/scratch"));
    assert!(values["SECRET"].len() >= 16);
    assert_eq!(values["DATA"], "/scratch/DATA");
    assert_eq!(values["COUNT"], "1");
    assert_eq!(values["NAME"], "test");
    assert_eq!(values["URL"], "http://localhost:8080");
    assert_eq!(values["PUID"], "1000");
    assert!(values["MEDIA"].ends_with("MEDIA"), "{}", values["MEDIA"]);
    assert_eq!(values["TZ"], "UTC");
}

#[test]
fn render_uses_defaults_for_missing_values() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("com.example.demo");
    let app_yaml = r#"app_id: com.example.demo
image: docker.io/example/demo
parameters:
  - { key: PUID, type: number, required: true, default: "1000", i18n: { en-US: { name: P, description: P } } }
i18n: { en-US: { name: Demo, description: Demo app, author: Example } }
"#;
    let compose = "services:\n  demo:\n    image: docker.io/example/demo:1.0.0\n    environment:\n      - PUID=${PUID}\n";
    write(&dir, app_yaml, compose);
    let entry = Entry::load(&dir).unwrap();
    let rendered = render(&entry, &BTreeMap::new(), false).unwrap();
    assert!(rendered.contains("PUID=1000"), "{rendered}");
    let rendered = render(
        &entry,
        &BTreeMap::from([("PUID".into(), "1001".into())]),
        false,
    )
    .unwrap();
    assert!(rendered.contains("PUID=1001"), "{rendered}");
}
