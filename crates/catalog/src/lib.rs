//! Catalog entries for UGOS Docker apps.
//!
//! An entry is a folder `catalog/<app_id>/` with `app.yaml` (a subset of UGOS's
//! `project.yaml`), `docker-compose.yaml` and a 256×256 `icon.png`. The catalog
//! app has root-equivalent access to Docker, so [`Entry::validate`] is the
//! policy every entry must pass before it is published.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use yaml_serde::Value;

pub mod scaffold;

pub const MANIFEST_FILE: &str = "app.yaml";
pub const COMPOSE_FILE: &str = "docker-compose.yaml";
pub const ICON_FILE: &str = "icon.png";

/// Variables UGOS fills in itself; compose files may use them undeclared.
const BUILTIN_VARIABLES: &[&str] = &["TZ"];

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Manifest {
    pub app_id: String,
    pub version: String,
    pub port: Option<u16>,
    #[serde(default)]
    pub open_type: Option<String>,
    #[serde(default)]
    pub tag_types: Vec<String>,
    #[serde(default)]
    pub parameters: Vec<Parameter>,
    #[serde(default)]
    pub i18n: BTreeMap<String, Text>,
    #[serde(default)]
    pub source_code_link: Vec<String>,
    #[serde(default)]
    pub license_agreement_link: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Parameter {
    pub key: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub multi: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_regexp: Option<String>,
    /// Catalog extension, not part of UGOS: the value smoke tests use for this parameter.
    #[serde(default, skip_serializing)]
    pub test_value: Option<String>,
    #[serde(default)]
    pub i18n: BTreeMap<String, ParameterText>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Text {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub official: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct ParameterText {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub dir: PathBuf,
    pub manifest: Manifest,
    pub manifest_text: String,
    pub compose_text: String,
    pub icon: Vec<u8>,
}

impl Entry {
    pub fn load(dir: &Path) -> Result<Self> {
        let read = |name: &str| {
            fs::read(dir.join(name))
                .with_context(|| format!("reading {}", dir.join(name).display()))
        };
        let manifest_text = String::from_utf8(read(MANIFEST_FILE)?)?;
        let compose_text = String::from_utf8(read(COMPOSE_FILE)?)?;
        let manifest = yaml_serde::from_str(&manifest_text)
            .with_context(|| format!("parsing {}", dir.join(MANIFEST_FILE).display()))?;
        Ok(Self {
            dir: dir.to_path_buf(),
            manifest,
            manifest_text,
            compose_text,
            icon: fs::read(dir.join(ICON_FILE)).unwrap_or_default(),
        })
    }

    /// Every policy violation, as one human-readable line each. Empty means publishable.
    pub fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let m = &self.manifest;

        let folder = self
            .dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if m.app_id != folder {
            problems.push(format!(
                "app_id {} must equal its folder name {folder}",
                m.app_id
            ));
        }
        let segments: Vec<&str> = m.app_id.split('.').collect();
        if segments.len() < 3
            || segments.iter().any(|s| {
                s.is_empty()
                    || !s
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            })
        {
            problems.push(format!(
                "app_id {} must be lowercase with at least 3 dot-separated parts",
                m.app_id
            ));
        }
        if !is_semver_core(&m.version) {
            problems.push(format!("version {} must look like x.y.z", m.version));
        }

        match m.i18n.get("en-US") {
            Some(t) if !t.name.is_empty() && !t.description.is_empty() && !t.author.is_empty() => {}
            _ => problems.push("i18n needs en-US with name, description and author".into()),
        }
        for p in &m.parameters {
            if !matches!(p.kind.as_str(), "string" | "number" | "path" | "password") {
                problems.push(format!("parameter {} has unknown type {}", p.key, p.kind));
            }
            if !p.i18n.contains_key("en-US") {
                problems.push(format!("parameter {} needs en-US text", p.key));
            }
        }

        match yaml_serde::from_str::<Value>(&self.compose_text) {
            Ok(compose) => self.check_compose(&compose, &mut problems),
            Err(e) => problems.push(format!("{COMPOSE_FILE} is not valid YAML: {e}")),
        }
        check_icon(&self.icon, &mut problems);
        problems
    }

    /// Image references of all services, in file order.
    pub fn images(&self) -> Vec<String> {
        let Ok(compose) = yaml_serde::from_str::<Value>(&self.compose_text) else {
            return Vec::new();
        };
        services(&compose)
            .filter_map(|(_, s)| s.get("image").and_then(Value::as_str).map(str::to_owned))
            .collect()
    }

    fn check_compose(&self, compose: &Value, problems: &mut Vec<String>) {
        let m = &self.manifest;
        let path_params: BTreeSet<&str> = m
            .parameters
            .iter()
            .filter(|p| p.kind == "path")
            .map(|p| p.key.as_str())
            .collect();
        let mut published = BTreeSet::new();

        for (name, service) in services(compose) {
            match service.get("image").and_then(Value::as_str) {
                Some(image) if is_pinned(image) => {}
                Some(image) => problems.push(format!(
                    "service {name}: image {image} must be pinned to a version tag, not latest"
                )),
                None => problems.push(format!(
                    "service {name}: needs an image (builds are not supported)"
                )),
            }
            if service.get("privileged").and_then(Value::as_bool) == Some(true) {
                problems.push(format!("service {name}: privileged is not allowed"));
            }
            for key in ["cap_add", "devices", "security_opt"] {
                if service.get(key).is_some() {
                    problems.push(format!("service {name}: {key} is not allowed"));
                }
            }
            for key in ["network_mode", "pid", "ipc"] {
                if service.get(key).and_then(Value::as_str) == Some("host") {
                    problems.push(format!("service {name}: {key}: host is not allowed"));
                }
            }
            for volume in service
                .get("volumes")
                .and_then(Value::as_sequence)
                .into_iter()
                .flatten()
            {
                let source = match volume {
                    Value::String(s) => s.split(':').next().unwrap_or_default().to_owned(),
                    other => other
                        .get("source")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                };
                let from_path_param =
                    variable_name(&source).is_some_and(|v| path_params.contains(v));
                if source.starts_with('/')
                    || source.starts_with('.')
                    || source.starts_with('~')
                    || (source.starts_with('$') && !from_path_param)
                {
                    problems.push(format!(
                        "service {name}: host mount {source} is not allowed; use a named volume or a path parameter"
                    ));
                }
            }
            for port in service
                .get("ports")
                .and_then(Value::as_sequence)
                .into_iter()
                .flatten()
            {
                if let Some(host) = host_port(port) {
                    published.insert(host);
                }
            }
        }

        if let Some(port) = m.port
            && !published.contains(&port)
        {
            problems.push(format!("port {port} is not published by any service"));
        }

        let declared: BTreeSet<&str> = m
            .parameters
            .iter()
            .map(|p| p.key.as_str())
            .chain(BUILTIN_VARIABLES.iter().copied())
            .collect();
        for var in variables(&self.compose_text) {
            if !declared.contains(var.as_str()) {
                problems.push(format!(
                    "compose uses ${{{var}}}, which is not a declared parameter"
                ));
            }
        }

        match renovate_image(&self.manifest_text) {
            None => {
                problems.push("version line needs a `# renovate: image=<ref>` annotation".into())
            }
            Some(annotated) => {
                let tag = self
                    .images()
                    .into_iter()
                    .find_map(|i| i.strip_prefix(&format!("{annotated}:")).map(str::to_owned));
                match tag {
                    None => problems.push(format!(
                        "renovate image {annotated} is not used in {COMPOSE_FILE}"
                    )),
                    Some(tag) if tag.trim_start_matches('v') != m.version => {
                        problems.push(format!(
                            "version {} must equal the tag {tag} of {annotated}",
                            m.version
                        ))
                    }
                    Some(_) => {}
                }
            }
        }
    }
}

/// Policy problems of all entries, prefixed with the app ID, plus rules that span
/// entries: no two apps may publish the same host port.
pub fn validate_all(entries: &[Entry]) -> Vec<String> {
    let mut problems: Vec<String> = entries
        .iter()
        .flat_map(|e| {
            e.validate()
                .into_iter()
                .map(move |p| format!("{}: {p}", e.manifest.app_id))
        })
        .collect();
    let mut owners: BTreeMap<u16, &str> = BTreeMap::new();
    for e in entries {
        if let Some(port) = e.manifest.port
            && let Some(first) = owners.insert(port, &e.manifest.app_id)
        {
            problems.push(format!(
                "{}: port {port} is already used by {first}",
                e.manifest.app_id
            ));
        }
    }
    problems
}

/// The compose file with every `${VAR}` replaced from `values`, ready for `docker compose`.
///
/// Substitution happens on parsed YAML strings, so a value can never inject YAML.
/// Required parameters must have a non-empty value. With `isolated`, published
/// ports move to random loopback ports so a test run cannot collide with real apps.
pub fn render(entry: &Entry, values: &BTreeMap<String, String>, isolated: bool) -> Result<String> {
    render_compose(
        &entry.manifest.parameters,
        &entry.compose_text,
        values,
        isolated,
    )
}

/// [`render`] for a compose file and its parameters from any source, such as `catalog.json`.
pub fn render_compose(
    parameters: &[Parameter],
    compose_text: &str,
    values: &BTreeMap<String, String>,
    isolated: bool,
) -> Result<String> {
    let missing: Vec<&str> = parameters
        .iter()
        .filter(|p| p.required && values.get(&p.key).is_none_or(String::is_empty))
        .map(|p| p.key.as_str())
        .collect();
    if !missing.is_empty() {
        anyhow::bail!("missing required parameters: {}", missing.join(", "));
    }

    let mut compose: Value = yaml_serde::from_str(compose_text)?;
    substitute(&mut compose, values);
    if isolated && let Some(services) = compose.get_mut("services").and_then(Value::as_mapping_mut)
    {
        for (_, service) in services.iter_mut() {
            if let Some(ports) = service.get_mut("ports").and_then(Value::as_sequence_mut) {
                for port in ports.iter_mut() {
                    if let Value::String(s) = port {
                        let container = s.rsplit(':').next().unwrap_or(s).to_owned();
                        *s = format!("127.0.0.1::{container}");
                    }
                }
            }
        }
    }
    Ok(yaml_serde::to_string(&compose)?)
}

fn substitute(node: &mut Value, values: &BTreeMap<String, String>) {
    match node {
        Value::String(s) => {
            for var in variables(s) {
                let value = values.get(&var).map(String::as_str).unwrap_or_default();
                *s = s.replace(&format!("${{{var}}}"), value);
            }
        }
        Value::Sequence(items) => items.iter_mut().for_each(|v| substitute(v, values)),
        Value::Mapping(map) => map.iter_mut().for_each(|(_, v)| substitute(v, values)),
        _ => {}
    }
}

/// Throwaway values for every parameter, for smoke tests: random secrets, a folder
/// per path parameter under `path_root`, `1` for numbers and `test` for strings.
pub fn test_values(entry: &Entry, path_root: &Path) -> BTreeMap<String, String> {
    let mut values = BTreeMap::from([("TZ".to_string(), "UTC".to_string())]);
    for p in &entry.manifest.parameters {
        let min = p.min_length.unwrap_or(0) as usize;
        let value = match p.kind.as_str() {
            _ if p.test_value.is_some() => p.test_value.clone().unwrap_or_default(),
            "password" => random_hex(min.max(32)),
            "path" => path_root.join(&p.key).display().to_string(),
            "number" => "1".into(),
            _ => format!("{:x<min$}", "test"),
        };
        values.insert(p.key.clone(), value);
    }
    values
}

fn random_hex(len: usize) -> String {
    use std::hash::{BuildHasher, RandomState};
    let mut out = String::new();
    while out.len() < len {
        out += &format!("{:016x}", RandomState::new().hash_one(out.len()));
    }
    out.truncate(len);
    out
}

/// Load every entry under `root`, sorted by folder name.
pub fn load_all(root: &Path) -> Result<Vec<Entry>> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.iter().map(|d| Entry::load(d)).collect()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Index {
    pub schema: u32,
    pub apps: Vec<IndexApp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexApp {
    pub id: String,
    pub version: String,
    pub port: Option<u16>,
    pub tags: Vec<String>,
    pub icon: String,
    pub images: Vec<String>,
    pub i18n: BTreeMap<String, Text>,
    pub parameters: Vec<Parameter>,
    pub source: Option<String>,
    pub compose: String,
}

/// The catalog.json document the catalog app reads; icons ship next to it as `<id>.png`.
pub fn index(entries: &[Entry]) -> Index {
    let mut apps: Vec<IndexApp> = entries
        .iter()
        .map(|e| IndexApp {
            id: e.manifest.app_id.clone(),
            version: e.manifest.version.clone(),
            port: e.manifest.port,
            tags: e.manifest.tag_types.clone(),
            icon: format!("{}.png", e.manifest.app_id),
            images: e.images(),
            i18n: e.manifest.i18n.clone(),
            parameters: e.manifest.parameters.clone(),
            source: e.manifest.source_code_link.first().cloned(),
            compose: e.compose_text.clone(),
        })
        .collect();
    apps.sort_by(|a, b| a.id.cmp(&b.id));
    Index { schema: 1, apps }
}

fn services(compose: &Value) -> impl Iterator<Item = (String, &Value)> {
    compose
        .get("services")
        .and_then(Value::as_mapping)
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.as_str().unwrap_or_default().to_owned(), v))
}

fn is_semver_core(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

fn is_pinned(image: &str) -> bool {
    if image.contains("@sha256:") {
        return true;
    }
    let last = image.rsplit('/').next().unwrap_or(image);
    matches!(last.split_once(':'), Some((_, tag)) if !tag.is_empty() && tag != "latest")
}

fn host_port(port: &Value) -> Option<u16> {
    match port {
        Value::String(s) => {
            let parts: Vec<&str> = s.split('/').next()?.split(':').collect();
            match parts.as_slice() {
                [host, _] | [_, host, _] => host.parse().ok(),
                _ => None,
            }
        }
        other => other.get("published").and_then(|p| match p {
            Value::Number(n) => n.as_u64().and_then(|n| u16::try_from(n).ok()),
            Value::String(s) => s.parse().ok(),
            _ => None,
        }),
    }
}

/// `${NAME}` or `$NAME` at the start of `s`.
fn variable_name(s: &str) -> Option<&str> {
    let rest = s.strip_prefix('$')?;
    let rest = rest.strip_prefix('{').unwrap_or(rest);
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

/// Every `${NAME}` referenced in a compose file, ignoring `$$` escapes.
fn variables(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = text;
    while let Some(i) = rest.find("${") {
        if i > 0 && rest.as_bytes()[i - 1] == b'$' {
            rest = &rest[i + 2..];
            continue;
        }
        let after = &rest[i + 2..];
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        if end > 0 {
            found.insert(after[..end].to_owned());
        }
        rest = &after[end..];
    }
    found
}

fn renovate_image(manifest_text: &str) -> Option<String> {
    manifest_text
        .lines()
        .find(|l| l.trim_start().starts_with("version:"))?
        .split_once("# renovate: image=")
        .map(|(_, image)| image.trim().to_owned())
}

fn check_icon(icon: &[u8], problems: &mut Vec<String>) {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if icon.is_empty() {
        problems.push(format!("{ICON_FILE} is missing; add a 256×256 PNG"));
        return;
    }
    if icon.len() < 24 || &icon[..8] != SIGNATURE || &icon[12..16] != b"IHDR" {
        problems.push(format!("{ICON_FILE} must be a PNG"));
        return;
    }
    let width = u32::from_be_bytes(icon[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(icon[20..24].try_into().unwrap());
    if (width, height) != (256, 256) {
        problems.push(format!("{ICON_FILE} must be 256×256, is {width}×{height}"));
    }
}
