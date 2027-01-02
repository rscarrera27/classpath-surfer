//! File patterns used for advisory freshness checks.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, ensure};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::config::Config;

const MARKER: &str = "sync-hints.json";

#[derive(Serialize, Deserialize, PartialEq)]
struct Hints {
    configurations: Vec<String>,
    patterns: Vec<String>,
    external_roots: Vec<PathBuf>,
    files: BTreeMap<PathBuf, (u64, SystemTime)>,
}

/// Compile paths once per scan. Restrict each walk to the literal prefix
/// before the first wildcard, including for paths outside the build.
fn compile(patterns: &[String]) -> Result<BTreeMap<PathBuf, GlobSet>> {
    let mut groups = BTreeMap::<PathBuf, GlobSetBuilder>::new();
    for pattern in patterns {
        ensure!(!pattern.is_empty(), "Empty path in sync_hint_paths");
        let path = Path::new(pattern);
        let prefix: PathBuf = path
            .components()
            .take_while(|part| {
                !part
                    .as_os_str()
                    .to_string_lossy()
                    .contains(['*', '?', '[', '{'])
            })
            .collect();
        let glob = path
            .strip_prefix(&prefix)?
            .to_str()
            .context("Invalid sync_hint_paths entry")?;
        let glob = GlobBuilder::new(glob)
            .literal_separator(true)
            .build()
            .with_context(|| format!("Invalid sync_hint_paths pattern '{pattern}'"))?;
        groups
            .entry(prefix)
            .or_insert_with(GlobSetBuilder::new)
            .add(glob);
    }
    groups
        .into_iter()
        .map(|(root, builder)| Ok((root, builder.build()?)))
        .collect()
}

fn collect(project: &Path, config: Config, external_roots: Vec<PathBuf>) -> Result<Hints> {
    let patterns = config.sync_hint_paths;
    let mut files = BTreeMap::new();
    for (prefix, globs) in compile(&patterns)? {
        let roots = std::iter::once(project).chain(
            external_roots
                .iter()
                .filter(|_| !prefix.is_absolute() && !prefix.starts_with(".."))
                .map(PathBuf::as_path),
        );
        for root in roots {
            let start = root.join(&prefix);
            if !start.try_exists()? {
                continue;
            }
            let entries = WalkDir::new(&start)
                .follow_root_links(false)
                .into_iter()
                .filter_entry(|e| {
                    e.depth() == 0
                        || !e.file_type().is_dir()
                        || !matches!(
                            e.file_name().to_str(),
                            Some(".git" | ".gradle" | ".classpath-surfer" | "build")
                        )
                });
            for entry in entries {
                let entry = entry?;
                let path = entry.path();
                if entry.file_type().is_dir()
                    || !globs.is_match(path.strip_prefix(&start)?)
                    || !path.is_file()
                {
                    continue;
                }
                let key = path.strip_prefix(project).unwrap_or(path).to_path_buf();
                let metadata = path.metadata()?;
                files.insert(key, (metadata.len(), metadata.modified()?));
            }
        }
    }
    Ok(Hints {
        configurations: config.configurations,
        patterns,
        external_roots,
        files,
    })
}

/// Check for changed patterns and added, modified or removed files.
pub fn check_build_files(project: &Path) -> Result<bool> {
    let path = project.join(".classpath-surfer").join(MARKER);
    if !path.try_exists()? {
        return Ok(true);
    }
    let saved: Hints = serde_json::from_slice(&std::fs::read(&path)?)
        .with_context(|| format!("parsing {}", path.display()))?;
    let config = Config::load(project)?;
    Ok(config.configurations != saved.configurations
        || config.sync_hint_paths != saved.patterns
        || collect(project, config, saved.external_roots.clone())? != saved)
}

pub(crate) fn save(project: &Path, dirs: BTreeSet<PathBuf>) -> Result<()> {
    // A recursive glob on the main root already covers all nested projects.
    let mut roots = Vec::<PathBuf>::new();
    for dir in dirs {
        if !dir.starts_with(project) && !roots.iter().any(|root| dir.starts_with(root)) {
            roots.push(dir);
        }
    }
    let path = project.join(".classpath-surfer").join(MARKER);
    let hints = match collect(project, Config::load(project)?, roots) {
        Ok(hints) => hints,
        Err(error) => {
            // A failed scan must not leave old hints looking current.
            if path.try_exists()? {
                std::fs::remove_file(path)?;
            }
            crate::output::warning(format_args!(
                "warning: Could not record sync_hint_paths: {error:#}. Check .classpath-surfer/config.json and file permissions."
            ));
            return Ok(());
        }
    };
    std::fs::write(path, serde_json::to_vec_pretty(&hints)?)?;
    Ok(())
}
