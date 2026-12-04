//! First drafts of catalog entries from a container image's own metadata.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result};
use serde_json::Value;

/// Host ports for catalog apps start here, clear of UGOS's own services.
pub const FIRST_PORT: u16 = 30300;

#[derive(Debug, Default)]
pub struct ImageInfo {
    pub tcp_ports: Vec<u16>,
    pub volumes: Vec<String>,
    labels: BTreeMap<String, String>,
}

impl ImageInfo {
    /// Parse the output of `docker image inspect <image>`.
    pub fn from_inspect(inspect: &Value) -> Result<Self> {
        let config = inspect
            .get(0)
            .and_then(|i| i.get("Config"))
            .context("docker inspect output has no Config")?;
        let keys = |field: &str| -> Vec<String> {
            config
                .get(field)
                .and_then(Value::as_object)
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default()
        };
        let mut tcp_ports: Vec<u16> = keys("ExposedPorts")
            .iter()
            .filter_map(|p| p.strip_suffix("/tcp").and_then(|n| n.parse().ok()))
            .collect();
        tcp_ports.sort_unstable();
        let labels = config
            .get("Labels")
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_owned())))
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self {
            tcp_ports,
            volumes: keys("Volumes"),
            labels,
        })
    }

    pub fn label(&self, key: &str) -> Option<&str> {
        self.labels
            .get(key)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }
}

pub struct Files {
    pub app_yaml: String,
    pub compose: String,
}

/// The lowest port from [`FIRST_PORT`] that no other entry publishes.
pub fn free_port(used: &BTreeSet<u16>) -> u16 {
    (FIRST_PORT..=u16::MAX)
        .find(|p| !used.contains(p))
        .expect("ports exhausted")
}

/// Draft `app.yaml` and `docker-compose.yaml` for `image` (`repo:tag`), published on `host_port`.
pub fn scaffold(app_id: &str, image: &str, info: &ImageInfo, host_port: u16) -> Files {
    let (repo, tag) = split_image(image);
    let service = app_id.rsplit('.').next().unwrap_or(app_id);
    let oci = |key: &str| info.label(&format!("org.opencontainers.image.{key}"));
    let quote = |s: &str| serde_json::to_string(s).expect("string serializes");

    let port = info.tcp_ports.first().map(|_| host_port);
    let mut app = format!(
        "spec_version: \"2.1\"\napp_id: {app_id}\nversion: {version} # renovate: image={repo}\n\
         support_arch: [amd64]\nproduct_series: [nasync]\ntag_types: [utility]\nis_docker_app: true\n",
        version = tag.trim_start_matches('v'),
    );
    if let Some(port) = port {
        app += &format!("port: {port}\n");
    }
    app += "open_type: tab\ndepend_fw_version: \"1.13.0.0000\"\ndepend_docker_version: \"1.7.0.0000\"\n";
    if let Some(source) = oci("source") {
        app += &format!(
            "source_code_link: [{0}]\nlicense_agreement_link: [{0}]\n",
            quote(source)
        );
    }
    app += &format!(
        "parameters: []\ni18n:\n  en-US:\n    name: {}\n    description: {}\n    author: {}\n",
        quote(oci("title").unwrap_or(service)),
        quote(oci("description").unwrap_or_default()),
        quote(oci("authors").or(oci("vendor")).unwrap_or_default()),
    );
    if let Some(url) = oci("url").or(oci("source")) {
        app += &format!("    official: {}\n", quote(url));
    }

    let mut compose =
        format!("services:\n  {service}:\n    image: {image}\n    restart: unless-stopped\n");
    if let (Some(host), Some(container)) = (port, info.tcp_ports.first()) {
        compose += &format!("    ports:\n      - {host}:{container}\n");
    }
    compose += "    environment:\n      - TZ=${TZ}\n";
    let volumes: Vec<(String, &String)> = info
        .volumes
        .iter()
        .enumerate()
        .map(|(i, path)| {
            (
                format!(
                    "{service}-data{}",
                    if i == 0 {
                        String::new()
                    } else {
                        format!("-{i}")
                    }
                ),
                path,
            )
        })
        .collect();
    if !volumes.is_empty() {
        compose += "    volumes:\n";
        for (name, path) in &volumes {
            compose += &format!("      - {name}:{path}\n");
        }
        compose += "\nvolumes:\n";
        for (name, _) in &volumes {
            compose += &format!("  {name}:\n");
        }
    }
    Files {
        app_yaml: app,
        compose,
    }
}

/// `registry/repo:tag` → (`registry/repo`, `tag`); a missing tag reads as `latest`.
pub fn split_image(image: &str) -> (&str, &str) {
    match image.rfind(':') {
        Some(i) if !image[i..].contains('/') => (&image[..i], &image[i + 1..]),
        _ => (image, "latest"),
    }
}
