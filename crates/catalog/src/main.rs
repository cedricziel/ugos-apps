use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::{Context, Result, bail};
use ugos_catalog::scaffold::{ImageInfo, free_port, scaffold, split_image};
use ugos_catalog::{
    COMPOSE_FILE, Entry, ICON_FILE, MANIFEST_FILE, index, load_all, render, test_values,
    validate_all,
};

const CATALOG: &str = "catalog";
const USAGE: &str = "usage:
  catalog validate [<app_id>...]                     check entries (all by default) against the policy
  catalog new <image:tag> [--id <app_id>]            draft catalog/<app_id>/ from an image's metadata
  catalog render <app_id> [--set KEY=VALUE]... [--isolated] [--test <path-root>]
                                                     print the compose file with values filled in
  catalog build <out-dir>                            write catalog.json and icons";

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<ExitCode> {
    let rest = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("validate") => validate(rest),
        Some("new") => new(rest),
        Some("render") => render_cmd(rest),
        Some("build") => {
            let [out] = rest else { bail!("{USAGE}") };
            build(out.into())
        }
        _ => {
            eprintln!("{USAGE}");
            Ok(ExitCode::FAILURE)
        }
    }
}

fn validate(ids: &[String]) -> Result<ExitCode> {
    let entries = load_all(Path::new(CATALOG))?;
    let selected: BTreeSet<&str> = if ids.is_empty() {
        entries.iter().map(|e| e.manifest.app_id.as_str()).collect()
    } else {
        ids.iter()
            .map(|i| i.trim_end_matches('/').rsplit('/').next().unwrap_or(i))
            .collect()
    };
    if let Some(unknown) = selected
        .iter()
        .find(|id| !entries.iter().any(|e| e.manifest.app_id == **id))
    {
        bail!("no catalog entry {unknown}");
    }
    let problems: Vec<String> = validate_all(&entries)
        .into_iter()
        .filter(|p| selected.iter().any(|id| p.starts_with(&format!("{id}: "))))
        .collect();
    for id in &selected {
        let failed = problems.iter().any(|p| p.starts_with(&format!("{id}: ")));
        println!("{}  {id}", if failed { "FAIL" } else { "ok  " });
    }
    for p in &problems {
        println!("  - {p}");
    }
    Ok(if problems.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn new(args: &[String]) -> Result<ExitCode> {
    let (image, id) = match args {
        [image] => (image, None),
        [image, flag, id] if flag == "--id" => (image, Some(id.clone())),
        _ => bail!("{USAGE}"),
    };
    let (repo, tag) = split_image(image);
    if tag == "latest" {
        bail!("give a pinned version tag, e.g. {repo}:1.2.3");
    }
    let id = id.unwrap_or_else(|| default_id(repo));
    let dir = Path::new(CATALOG).join(&id);
    if dir.exists() {
        bail!("{} already exists", dir.display());
    }

    docker(&["pull", "--platform", "linux/amd64", image])?;
    let inspect = docker(&["image", "inspect", image])?;
    let info = ImageInfo::from_inspect(&serde_json::from_slice(&inspect)?)?;
    let used = load_all(Path::new(CATALOG))?
        .iter()
        .filter_map(|e| e.manifest.port)
        .collect();
    let files = scaffold(&id, image, &info, free_port(&used));

    fs::create_dir_all(&dir)?;
    fs::write(dir.join(MANIFEST_FILE), files.app_yaml)?;
    fs::write(dir.join(COMPOSE_FILE), files.compose)?;
    println!("drafted {}", dir.display());
    println!(
        "next: add a 256×256 {ICON_FILE}, review settings and secrets, then run scripts/validate.sh {id}"
    );
    Ok(ExitCode::SUCCESS)
}

fn render_cmd(args: &[String]) -> Result<ExitCode> {
    let Some((id, flags)) = args.split_first() else {
        bail!("{USAGE}")
    };
    let mut values = BTreeMap::from([("TZ".to_string(), "UTC".to_string())]);
    let mut isolated = false;
    let mut test_root: Option<String> = None;
    let mut flags = flags.iter();
    while let Some(flag) = flags.next() {
        match flag.as_str() {
            "--isolated" => isolated = true,
            "--test" => test_root = Some(flags.next().context("--test needs a folder")?.clone()),
            "--set" => {
                let pair = flags.next().context("--set needs KEY=VALUE")?;
                let (k, v) = pair.split_once('=').context("--set needs KEY=VALUE")?;
                values.insert(k.into(), v.into());
            }
            other => bail!("unknown flag {other}"),
        }
    }
    let entry = Entry::load(&Path::new(CATALOG).join(id))?;
    if let Some(root) = test_root {
        let mut defaults = test_values(&entry, Path::new(&root));
        defaults.append(&mut values);
        values = defaults;
        isolated = true;
    }
    print!("{}", render(&entry, &values, isolated)?);
    Ok(ExitCode::SUCCESS)
}

fn build(out: PathBuf) -> Result<ExitCode> {
    let entries = load_all(Path::new(CATALOG))?;
    let problems = validate_all(&entries);
    if !problems.is_empty() {
        bail!(
            "invalid catalog, run `catalog validate`:\n{}",
            problems.join("\n")
        );
    }
    fs::create_dir_all(&out)?;
    for e in &entries {
        fs::copy(
            e.dir.join(ICON_FILE),
            out.join(format!("{}.png", e.manifest.app_id)),
        )?;
    }
    fs::write(
        out.join("catalog.json"),
        serde_json::to_vec_pretty(&index(&entries))?,
    )?;
    println!("wrote {} apps to {}", entries.len(), out.display());
    Ok(ExitCode::SUCCESS)
}

/// `ghcr.io/owner/my-app` → `io.ghcr.owner.myapp`; Docker Hub images get `io.docker`.
fn default_id(repo: &str) -> String {
    let mut parts: Vec<&str> = repo.split('/').collect();
    if parts.len() < 2 || !parts[0].contains('.') {
        parts.insert(0, "docker.io");
    }
    let host: Vec<&str> = parts[0].split('.').rev().filter(|p| *p != "www").collect();
    host.into_iter()
        .chain(parts[1..].iter().copied())
        .map(|p| {
            p.to_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
        })
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(".")
}

fn docker(args: &[&str]) -> Result<Vec<u8>> {
    let out = Command::new("docker")
        .args(args)
        .output()
        .context("running docker")?;
    if !out.status.success() {
        bail!(
            "docker {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(out.stdout)
}
