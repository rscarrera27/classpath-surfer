//! Index freshness checks for export configuration, Gradle inputs, and local files.

/// Build and convention-plugin script modification checks.
pub mod buildfiles;
/// Gradle lockfile SHA-256 comparison.
pub mod lockfile;
/// Marker persistence after a successful sync.
pub mod writer;

use std::path::Path;

use anyhow::Result;
use sha2::{Digest, Sha256};

use crate::config::Config;
use crate::index::compat;
use crate::manifest::{ClasspathManifest, MANIFEST_FILE};

pub(crate) const EXPORT_CONFIG_HASH_FILE: &str = "export-config-hash";

/// Check the index format and all tracked dependency inputs.
pub fn is_stale(project_dir: &Path) -> Result<bool> {
    let version = compat::stored_version(&project_dir.join(".classpath-surfer/index"))?;
    if version != Some(compat::INDEX_VERSION)
        || !project_dir
            .join(".classpath-surfer")
            .join(MANIFEST_FILE)
            .exists()
    {
        return Ok(true);
    }
    dependencies_changed(project_dir, &ClasspathManifest::load(project_dir)?)
}

pub(crate) fn dependencies_changed(
    project_dir: &Path,
    manifest: &ClasspathManifest,
) -> Result<bool> {
    if export_config_changed(project_dir)? {
        return Ok(true);
    }
    if lockfile::check_lockfile(project_dir)? == Some(true) {
        return Ok(true);
    }

    // File dependencies can change without any Gradle script being edited.
    for artifact in manifest.artifacts.iter().filter(|artifact| artifact.local) {
        let metadata = std::fs::metadata(&artifact.jar_path).ok();
        let modified = metadata
            .as_ref()
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_millis() as u64);
        if metadata.as_ref().map(|metadata| metadata.len()) != artifact.size
            || modified != artifact.modified
        {
            return Ok(true);
        }
    }

    buildfiles::check_build_files(project_dir)
}

/// Hash only settings that change which configurations Gradle exports.
/// Decompiler and process-timeout settings do not invalidate symbol data.
pub(crate) fn current_export_config_hash(project_dir: &Path) -> Result<String> {
    let config = Config::load(project_dir)?;
    let mut hasher = Sha256::new();
    hasher.update(b"classpath-surfer export configurations v1\0");
    hasher.update(serde_json::to_vec(&config.configurations)?);
    Ok(hex::encode(hasher.finalize()))
}

fn export_config_changed(project_dir: &Path) -> Result<bool> {
    let path = project_dir
        .join(".classpath-surfer")
        .join(EXPORT_CONFIG_HASH_FILE);
    let saved = match std::fs::read_to_string(path) {
        Ok(saved) => saved,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(true),
        Err(error) => return Err(error.into()),
    };
    Ok(saved.trim() != current_export_config_hash(project_dir)?)
}
