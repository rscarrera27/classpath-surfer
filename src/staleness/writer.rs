//! Staleness marker persistence after a successful sync.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::Result;

/// Save export configuration and advisory file hints.
pub fn update_markers(project_dir: &Path, export_dir: &Path) -> Result<()> {
    let mut dirs = BTreeSet::from([project_dir.to_path_buf()]);
    for entry in std::fs::read_dir(export_dir)? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            let project_dirs: Vec<PathBuf> = serde_json::from_slice(&std::fs::read(path)?)?;
            dirs.extend(project_dirs);
        }
    }
    super::buildfiles::save(project_dir, dirs)
}
