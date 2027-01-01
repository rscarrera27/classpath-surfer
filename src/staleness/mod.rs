//! Index freshness checks for export configuration, Gradle inputs, and local files.

/// Advisory configuration and file checks.
pub mod buildfiles;
/// Marker persistence after a successful sync.
pub mod writer;

use std::path::Path;

use anyhow::Result;

use crate::index::compat;
use crate::manifest::MANIFEST_FILE;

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
    buildfiles::check_build_files(project_dir)
}
