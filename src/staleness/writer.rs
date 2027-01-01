//! Staleness marker persistence after a successful sync.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use anyhow::Result;
use sha2::{Digest, Sha256};

use super::buildfiles::{collect_build_files, file_mtime, path_key};
use super::{EXPORT_CONFIG_HASH_FILE, current_export_config_hash};

/// Save export configuration, lockfile state, project directories, and input mtimes.
pub fn update_markers(project_dir: &Path, export_dir: &Path) -> Result<()> {
    let surfer_dir = project_dir.join(".classpath-surfer");
    let lockfile = project_dir.join("gradle.lockfile");
    if lockfile.exists() {
        let hash = format!("{:x}", Sha256::digest(std::fs::read(&lockfile)?));
        std::fs::write(surfer_dir.join("lockfile-hash"), hash)?;
    }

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
    // buildSrc is an implicit included build and is not always in allprojects.
    let with_build_src: Vec<_> = dirs
        .iter()
        .flat_map(|dir| {
            let build_src = dir.join("buildSrc");
            [dir.clone(), build_src]
        })
        .filter(|dir| dir.is_dir())
        .collect();
    dirs.extend(with_build_src);

    let stored_dirs: Vec<String> = dirs.iter().map(|dir| path_key(project_dir, dir)).collect();
    std::fs::write(
        surfer_dir.join("build-input-dirs.json"),
        serde_json::to_string_pretty(&stored_dirs)?,
    )?;

    let mut mtimes = HashMap::new();
    for dir in &dirs {
        for path in collect_build_files(dir) {
            if let Some(mtime) = file_mtime(&path) {
                mtimes.insert(path_key(project_dir, &path), mtime);
            }
        }
    }
    std::fs::write(
        surfer_dir.join("build-file-mtimes.json"),
        serde_json::to_string_pretty(&mtimes)?,
    )?;
    std::fs::write(
        surfer_dir.join(EXPORT_CONFIG_HASH_FILE),
        current_export_config_hash(project_dir)?,
    )?;
    Ok(())
}
