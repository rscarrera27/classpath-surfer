//! Staleness marker persistence after a successful refresh.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use sha2::{Digest, Sha256};

use super::buildfiles::BUILD_FILES;

/// Update all staleness markers for the project.
///
/// Saves the lockfile SHA-256 hash (if `gradle.lockfile` exists) and
/// records the current modification times of all tracked build files.
pub fn update_markers(project_dir: &Path, export_dir: &Path) -> Result<()> {
    let surfer_dir = project_dir.join(".classpath-surfer");

    // Save lockfile hash if lockfile exists
    let lockfile = project_dir.join("gradle.lockfile");
    if lockfile.exists() {
        let content = std::fs::read(&lockfile)?;
        let hash = format!("{:x}", Sha256::digest(&content));
        std::fs::write(surfer_dir.join("lockfile-hash"), &hash)?;
    }

    // Save build file mtimes
    save_build_file_mtimes(project_dir, &surfer_dir, export_dir)?;

    Ok(())
}

fn save_build_file_mtimes(project_dir: &Path, surfer_dir: &Path, export_dir: &Path) -> Result<()> {
    let mut mtimes: HashMap<String, u64> = HashMap::new();

    // Collect from root
    collect_mtimes(project_dir, project_dir, BUILD_FILES, &mut mtimes);

    // Gradle knows which projects participate, including composite builds.
    for entry in std::fs::read_dir(export_dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "json") {
            let dirs: Vec<PathBuf> = serde_json::from_slice(&std::fs::read(path)?)?;
            for dir in dirs {
                collect_mtimes(project_dir, &dir, BUILD_FILES, &mut mtimes);
            }
        }
    }

    let json = serde_json::to_string_pretty(&mtimes)?;
    std::fs::write(surfer_dir.join("build-file-mtimes.json"), json)?;

    Ok(())
}

/// Collect modification times for build files, storing paths relative to `project_dir`.
fn collect_mtimes(
    project_dir: &Path,
    dir: &Path,
    filenames: &[&str],
    mtimes: &mut HashMap<String, u64>,
) {
    for filename in filenames {
        let path = dir.join(filename);
        if let Ok(meta) = std::fs::metadata(&path)
            && let Ok(modified) = meta.modified()
            && let Ok(duration) = modified.duration_since(std::time::UNIX_EPOCH)
        {
            // Store relative path so the project remains portable across symlinks
            // and directory moves (e.g. macOS /var → /private/var).
            let rel = path
                .strip_prefix(project_dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            mtimes.insert(rel, duration.as_secs());
        }
    }
}
