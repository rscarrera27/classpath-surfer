//! Classpath manifest model.
//!
//! The manifest owns the relationship between Gradle classpaths and JAR files.
//! Symbols in the Tantivy index only identify their originating JAR, so moving a
//! dependency between configurations never requires rewriting symbol documents.

/// Artifact-level diff between manifests for incremental re-indexing.
pub mod diff;
/// Per-project Gradle export merging.
pub mod merge;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::CliError;

/// Manifest file name inside `.classpath-surfer/`.
pub const MANIFEST_FILE: &str = "manifest.json";

/// Resolved artifacts, classpath membership, and resolution failures for a build.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClasspathManifest {
    /// Gradle version that produced this manifest, when supplied by the exporter.
    #[serde(default)]
    pub gradle_version: String,
    /// Export timestamp retained for diagnostics.
    #[serde(default)]
    pub extraction_timestamp: String,
    /// Unique binary JARs. Artifact identity is the JAR path, not its GAV.
    pub artifacts: Vec<ArtifactInfo>,
    /// Exact Gradle classpath name to ordered indices into [`artifacts`](Self::artifacts).
    pub classpaths: BTreeMap<String, Vec<usize>>,
    /// Configurations Gradle could not resolve.
    #[serde(default)]
    pub failures: Vec<ResolutionFailure>,
}

/// A single binary JAR and its optional source JAR.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtifactInfo {
    /// Maven coordinates, or a `local:<file name>` identifier for file dependencies.
    pub gav: String,
    /// Absolute path to the binary JAR.
    #[serde(rename = "jar")]
    pub jar_path: PathBuf,
    /// Absolute path to the source JAR, if one was resolved.
    #[serde(
        rename = "sourceJar",
        alias = "source_jar_path",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub source_jar_path: Option<PathBuf>,
    /// Binary JAR size in bytes, used to detect changed local files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Binary JAR modification time in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<u64>,
    /// Whether this is a file dependency rather than a module dependency.
    #[serde(default)]
    pub local: bool,
}

impl ArtifactInfo {
    /// Return the Maven coordinates or local artifact identifier.
    pub fn gav(&self) -> &str {
        &self.gav
    }

    /// Return the canonical string key used by the index and incremental diff.
    pub fn jar_key(&self) -> String {
        self.jar_path.to_string_lossy().into_owned()
    }
}

/// A Gradle configuration resolution failure.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResolutionFailure {
    /// Exact classpath name, such as `:app:compileClasspath`.
    pub classpath: String,
    /// Gradle's resolution error.
    pub cause: String,
}

impl ClasspathManifest {
    /// An empty manifest, useful for exports without JVM projects.
    pub fn empty() -> Self {
        Self {
            gradle_version: String::new(),
            extraction_timestamp: String::new(),
            artifacts: Vec::new(),
            classpaths: BTreeMap::new(),
            failures: Vec::new(),
        }
    }

    /// Load the manifest from a project directory.
    pub fn load(project_dir: &Path) -> anyhow::Result<Self> {
        let path = project_dir.join(".classpath-surfer").join(MANIFEST_FILE);
        let json = std::fs::read_to_string(&path)?;
        let manifest: Self = serde_json::from_str(&json)?;
        for (name, indices) in &manifest.classpaths {
            if let Some(index) = indices.iter().find(|&&i| i >= manifest.artifacts.len()) {
                anyhow::bail!("Classpath '{name}' references missing artifact {index}");
            }
        }
        Ok(manifest)
    }

    /// Return every known classpath, including failed resolutions, in stable order.
    pub fn classpath_names(&self) -> BTreeSet<&str> {
        self.classpaths
            .keys()
            .map(String::as_str)
            .chain(self.failures.iter().map(|f| f.classpath.as_str()))
            .collect()
    }

    /// Select artifact indices for an exact Gradle classpath.
    ///
    /// Without a classpath, every artifact is selected. Any recorded resolution
    /// failure makes that selection fail closed instead of returning partial data.
    pub fn select_artifacts(&self, classpath: Option<&str>) -> anyhow::Result<Vec<usize>> {
        let relevant_failures: Vec<_> = self
            .failures
            .iter()
            .filter(|failure| classpath.is_none_or(|name| name == failure.classpath))
            .collect();
        if !relevant_failures.is_empty() {
            let details = relevant_failures
                .iter()
                .map(|failure| format!("  {}: {}", failure.classpath, failure.cause))
                .collect::<Vec<_>>()
                .join("\n");
            return Err(CliError::general(
                "CLASSPATH_RESOLUTION_FAILED",
                format!(
                    "Gradle could not resolve the requested classpath{}:\n{details}\n\
                     Fix the dependency resolution and run `classpath-surfer sync`.",
                    if classpath.is_some() { "" } else { "s" }
                ),
            )
            .with_suggested_command("classpath-surfer sync")
            .into());
        }

        if let Some(name) = classpath {
            let Some(indices) = self.classpaths.get(name) else {
                let valid = self
                    .classpath_names()
                    .into_iter()
                    .map(|known| format!("  {known}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                return Err(CliError::usage(
                    "UNKNOWN_CLASSPATH",
                    format!(
                        "Unknown classpath '{name}'.\nValid classpaths:\n{}",
                        if valid.is_empty() {
                            "  (none)".to_string()
                        } else {
                            valid
                        }
                    ),
                )
                .into());
            };
            return Ok(indices.clone());
        }

        Ok((0..self.artifacts.len()).collect())
    }

    /// Return selected artifacts in manifest order.
    pub fn selected_artifacts(
        &self,
        classpath: Option<&str>,
    ) -> anyhow::Result<Vec<&ArtifactInfo>> {
        Ok(self
            .select_artifacts(classpath)?
            .into_iter()
            .map(|index| &self.artifacts[index])
            .collect())
    }

    /// Find an artifact by its exact JAR path string.
    pub fn artifact_by_jar(&self, jar: &str) -> Option<&ArtifactInfo> {
        self.artifacts
            .iter()
            .find(|artifact| artifact.jar_key() == jar)
    }
}
