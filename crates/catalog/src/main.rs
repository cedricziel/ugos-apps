use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use ugos_catalog::{Entry, ICON_FILE, index, load_all};

const USAGE: &str = "usage:
  catalog validate [<catalog-dir>|<entry-dir>...]   check entries against the policy
  catalog build <catalog-dir> <out-dir>             write catalog.json and icons";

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
    match args.first().map(String::as_str) {
        Some("validate") => validate(&args[1..]),
        Some("build") => {
            let [root, out] = &args[1..] else {
                bail!("{USAGE}")
            };
            build(root.into(), out.into())
        }
        _ => {
            eprintln!("{USAGE}");
            Ok(ExitCode::FAILURE)
        }
    }
}

fn entries(paths: &[String]) -> Result<Vec<Entry>> {
    let paths: Vec<PathBuf> = if paths.is_empty() {
        vec!["catalog".into()]
    } else {
        paths.iter().map(PathBuf::from).collect()
    };
    let mut all = Vec::new();
    for path in paths {
        if path.join(ugos_catalog::MANIFEST_FILE).exists() {
            all.push(Entry::load(&path)?);
        } else {
            all.extend(load_all(&path).with_context(|| format!("reading {}", path.display()))?);
        }
    }
    Ok(all)
}

fn validate(paths: &[String]) -> Result<ExitCode> {
    let mut failed = false;
    for entry in entries(paths)? {
        let problems = entry.validate();
        if problems.is_empty() {
            println!("ok    {}", entry.manifest.app_id);
        } else {
            failed = true;
            println!("FAIL  {}", entry.manifest.app_id);
            for p in problems {
                println!("      - {p}");
            }
        }
    }
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn build(root: PathBuf, out: PathBuf) -> Result<ExitCode> {
    let entries = load_all(&root)?;
    let invalid: Vec<&str> = entries
        .iter()
        .filter(|e| !e.validate().is_empty())
        .map(|e| e.manifest.app_id.as_str())
        .collect();
    if !invalid.is_empty() {
        bail!(
            "invalid entries, run `catalog validate`: {}",
            invalid.join(", ")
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
