//! Index staleness detection and marker persistence.
//!
//! Determines whether the local symbol index is out-of-date by comparing
//! the index version, lockfile hash and build-file modification times against the
//! current project state.  After a successful refresh,
//! [`writer::update_markers`](crate::staleness::writer::update_markers) saves new staleness markers.

/// Build file modification time comparison.
pub mod buildfiles;
/// Gradle lockfile SHA-256 hash comparison.
pub mod lockfile;
/// Staleness marker persistence after a successful refresh.
pub mod writer;

use std::path::Path;

use crate::index::compat;
use anyhow::Result;

/// Check the index format before comparing project inputs.
pub fn is_stale(project_dir: &Path) -> Result<bool> {
    let version = compat::stored_version(&project_dir.join(".classpath-surfer/index"))?;
    Ok(version != Some(compat::INDEX_VERSION) || dependencies_changed(project_dir)?)
}

pub(crate) fn dependencies_changed(project_dir: &Path) -> Result<bool> {
    let surfer_dir = project_dir.join(".classpath-surfer");
    if !surfer_dir.join("indexed-manifest.json").exists() {
        // No index at all
        return Ok(true);
    }

    // The root lockfile does not cover included builds.
    if lockfile::check_lockfile(project_dir)? == Some(true) {
        return Ok(true);
    }

    // Also check build files across all participating projects.
    buildfiles::check_build_files(project_dir)
}
