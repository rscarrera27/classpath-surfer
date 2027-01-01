//! Index freshness checks for Gradle inputs and local file dependencies.

/// Build and convention-plugin script modification checks.
pub mod buildfiles;
/// Gradle lockfile SHA-256 comparison.
pub mod lockfile;
/// Marker persistence after a successful sync.
pub mod writer;

use std::path::Path;

use anyhow::Result;

use crate::index::compat;
use crate::manifest::{ClasspathManifest, MANIFEST_FILE};

/// Check the index format and all tracked dependency inputs.
pub fn is_stale(project_dir: &Path) -> Result<bool> {
    let version = compat::stored_version(&project_dir.join(".classpath-surfer/index"))?;
    Ok(version != Some(compat::INDEX_VERSION) || dependencies_changed(project_dir)?)
}

pub(crate) fn dependencies_changed(project_dir: &Path) -> Result<bool> {
    let surfer_dir = project_dir.join(".classpath-surfer");
    if !surfer_dir.join(MANIFEST_FILE).exists() {
        return Ok(true);
    }
    if lockfile::check_lockfile(project_dir)? == Some(true) {
        return Ok(true);
    }

    // File dependencies can change without any Gradle script being edited.
    let manifest = ClasspathManifest::load(project_dir)?;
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
