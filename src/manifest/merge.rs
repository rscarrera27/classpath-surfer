//! Merge temporary per-project Gradle exports into the normalized manifest.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::error::CliError;

use super::{ArtifactInfo, ClasspathManifest, ResolutionFailure};

#[derive(Debug, Deserialize)]
struct ProjectExport {
    module_path: String,
    artifacts: Vec<ExportArtifact>,
    classpaths: BTreeMap<String, Vec<usize>>,
    #[serde(default)]
    failures: Vec<ResolutionFailure>,
}

#[derive(Debug, Deserialize)]
struct ExportArtifact {
    gav: String,
    #[serde(rename = "jar")]
    jar_path: PathBuf,
    #[serde(rename = "sourceJar", default)]
    source_jar_path: Option<PathBuf>,
    #[serde(default)]
    local: bool,
}

/// Read and merge all per-project JSON files from a Gradle export directory.
pub fn merge_module_manifests(export_dir: &Path) -> Result<ClasspathManifest> {
    let surfer_dir = export_dir.join("classpath-surfer");
    if !surfer_dir.exists() {
        return Err(CliError::resource_not_found(
            "GRADLE_OUTPUT_MISSING",
            format!(
                "No classpath-surfer output found in {}. Did the Gradle task run?",
                surfer_dir.display()
            ),
        )
        .into());
    }

    let mut exports = Vec::new();
    for entry in std::fs::read_dir(&surfer_dir)
        .with_context(|| format!("reading {}", surfer_dir.display()))?
    {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            let content = std::fs::read_to_string(&path)
                .with_context(|| format!("reading {}", path.display()))?;
            let export: ProjectExport = serde_json::from_str(&content)
                .with_context(|| format!("parsing {}", path.display()))?;
            exports.push(export);
        }
    }
    if exports.is_empty() {
        return Err(CliError::resource_not_found(
            "NO_MANIFESTS",
            format!("No project manifests found in {}", surfer_dir.display()),
        )
        .into());
    }
    exports.sort_by(|a, b| a.module_path.cmp(&b.module_path));

    // First translate each export's local indices to JAR paths. Only artifacts
    // referenced by a successfully resolved classpath enter the merged manifest.
    let mut artifacts_by_path: BTreeMap<PathBuf, ArtifactInfo> = BTreeMap::new();
    let mut classpath_jars: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    let mut failures = Vec::new();

    for export in exports {
        failures.extend(export.failures);
        for (classpath, indices) in export.classpaths {
            let jars = classpath_jars.entry(classpath).or_default();
            for index in indices {
                let Some(exported) = export.artifacts.get(index) else {
                    return Err(CliError::general(
                        "INVALID_GRADLE_EXPORT",
                        format!(
                            "Project '{}' references missing artifact index {index}",
                            export.module_path
                        ),
                    )
                    .into());
                };
                let artifact = artifacts_by_path
                    .entry(exported.jar_path.clone())
                    .or_insert_with(|| artifact_info(exported));
                if artifact.source_jar_path.is_none() && exported.source_jar_path.is_some() {
                    artifact.source_jar_path = exported.source_jar_path.clone();
                }
                jars.push(exported.jar_path.clone());
            }
        }
    }

    let artifacts: Vec<_> = artifacts_by_path.into_values().collect();
    let indices: BTreeMap<_, _> = artifacts
        .iter()
        .enumerate()
        .map(|(index, artifact)| (artifact.jar_path.clone(), index))
        .collect();
    let classpaths = classpath_jars
        .into_iter()
        .map(|(classpath, jars)| {
            let mut seen = BTreeSet::new();
            let ordered = jars
                .into_iter()
                .filter(|jar| seen.insert(jar.clone()))
                .map(|jar| indices[&jar])
                .collect();
            (classpath, ordered)
        })
        .collect();
    failures.sort_by(|a, b| (&a.classpath, &a.cause).cmp(&(&b.classpath, &b.cause)));
    failures.dedup();

    Ok(ClasspathManifest {
        gradle_version: String::new(),
        extraction_timestamp: String::new(),
        artifacts,
        classpaths,
        failures,
    })
}

fn artifact_info(exported: &ExportArtifact) -> ArtifactInfo {
    let metadata = if exported.local {
        std::fs::metadata(&exported.jar_path).ok()
    } else {
        None
    };
    let modified = metadata
        .as_ref()
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64);
    ArtifactInfo {
        gav: exported.gav.clone(),
        jar_path: exported.jar_path.clone(),
        source_jar_path: exported.source_jar_path.clone(),
        size: metadata.map(|metadata| metadata.len()),
        modified,
        local: exported.local,
    }
}
