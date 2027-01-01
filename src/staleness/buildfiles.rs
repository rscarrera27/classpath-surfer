//! Build-script and convention-plugin modification tracking.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Build files tracked directly in every participating Gradle project.
pub const BUILD_FILES: &[&str] = &[
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
    "gradle.properties",
    "gradle/libs.versions.toml",
    "gradle/wrapper/gradle-wrapper.properties",
];

/// Source directories that can contain precompiled convention plugin scripts.
pub const CONVENTION_SCRIPT_DIRS: &[&str] = &["src/main/groovy", "src/main/kotlin"];

/// Check tracked files for modifications, deletion, and newly added scripts.
pub fn check_build_files(project_dir: &Path) -> Result<bool> {
    let surfer_dir = project_dir.join(".classpath-surfer");
    let mtimes_path = surfer_dir.join("build-file-mtimes.json");
    if !mtimes_path.exists() {
        return Ok(true);
    }

    let saved_mtimes: HashMap<String, u64> = serde_json::from_str(
        &std::fs::read_to_string(&mtimes_path)
            .with_context(|| format!("reading {}", mtimes_path.display()))?,
    )
    .with_context(|| format!("parsing {}", mtimes_path.display()))?;
    for (key, saved_mtime) in &saved_mtimes {
        let path = project_dir.join(key);
        if file_mtime(&path) != Some(*saved_mtime) {
            return Ok(true);
        }
    }

    let dirs_path = surfer_dir.join("build-input-dirs.json");
    let dirs: Vec<PathBuf> = if dirs_path.exists() {
        serde_json::from_str(
            &std::fs::read_to_string(&dirs_path)
                .with_context(|| format!("reading {}", dirs_path.display()))?,
        )
        .with_context(|| format!("parsing {}", dirs_path.display()))?
    } else {
        vec![project_dir.to_path_buf()]
    };
    for dir in dirs {
        let dir = if dir.is_absolute() {
            dir
        } else {
            project_dir.join(dir)
        };
        for path in collect_build_files(&dir) {
            if !saved_mtimes.contains_key(&path_key(project_dir, &path)) {
                return Ok(true);
            }
        }
    }

    Ok(false)
}

/// Collect standard build files and convention plugin scripts below a project.
pub fn collect_build_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for filename in BUILD_FILES {
        let path = dir.join(filename);
        if path.is_file() {
            files.push(path);
        }
    }
    for script_dir in CONVENTION_SCRIPT_DIRS {
        collect_gradle_scripts(&dir.join(script_dir), &mut files);
    }
    files.sort();
    files
}

/// Store a path relative to the main project whenever possible.
pub(crate) fn path_key(project_dir: &Path, path: &Path) -> String {
    path.strip_prefix(project_dir)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn file_mtime(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis() as u64)
}

fn collect_gradle_scripts(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_gradle_scripts(&path, files);
        } else if path.is_file()
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".gradle") || name.ends_with(".gradle.kts"))
        {
            files.push(path);
        }
    }
}
