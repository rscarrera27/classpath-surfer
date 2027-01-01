//! First-time setup and JAR-level incremental index synchronization.

use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use rayon::prelude::*;

use crate::config::Config;
use crate::gradle::{init_script, runner};
use crate::index::{compat, writer};
use crate::manifest::{self, MANIFEST_FILE, diff, merge};
use crate::model::SyncOutput;
use crate::staleness;

/// Install project files when needed and synchronize the index.
pub fn run(project_dir: &Path, rebuild: bool) -> Result<SyncOutput> {
    run_with_java_home(project_dir, rebuild, None)
}

/// Synchronize with an optional `JAVA_HOME` override, used by compatibility tests.
pub fn run_with_java_home(
    project_dir: &Path,
    rebuild: bool,
    java_home: Option<&Path>,
) -> Result<SyncOutput> {
    install(project_dir)?;
    let config = Config::load(project_dir)?;
    let surfer_dir = project_dir.join(".classpath-surfer");
    let index_dir = surfer_dir.join("index");
    let manifest_path = surfer_dir.join(MANIFEST_FILE);
    let stored_version = compat::stored_version(&index_dir)?;
    let previous = if manifest_path.exists() {
        manifest::ClasspathManifest::load(project_dir).ok()
    } else {
        None
    };
    let full_rebuild = rebuild
        || stored_version != Some(compat::INDEX_VERSION)
        || previous.is_none()
        || !writer::is_index_schema_current(&index_dir);

    if !full_rebuild
        && previous
            .as_ref()
            .is_some_and(|manifest| manifest.failures.is_empty())
        && !staleness::dependencies_changed(project_dir)?
    {
        return Ok(SyncOutput {
            mode: "up_to_date".to_string(),
            artifacts_processed: 0,
            symbols_indexed: 0,
            failures: Vec::new(),
        });
    }

    eprintln!("Resolving classpaths with Gradle...");
    let export_dir = tempfile::tempdir_in(surfer_dir.canonicalize()?)?;
    runner::run_export_task(
        project_dir,
        &surfer_dir.join("init-script.gradle"),
        export_dir.path(),
        &config.configurations,
        java_home,
        config.gradle_timeout.unwrap_or(300),
    )?;
    let current = merge::merge_module_manifests(export_dir.path())?;

    let open_result = writer::open_or_create_index(&index_dir)?;
    let fields = writer::SchemaFields::new(&open_result.index.schema());
    let mut index_writer = writer::create_writer(&open_result.index)?;
    let full_rebuild = full_rebuild || open_result.schema_rebuilt;
    let manifest_diff = if full_rebuild {
        index_writer.delete_all_documents()?;
        diff::ManifestDiff::default()
    } else {
        diff::compute_diff(&current, previous.as_ref().unwrap())
    };

    let targets: Vec<_> = if full_rebuild {
        current.artifacts.iter().collect()
    } else {
        current
            .artifacts
            .iter()
            .filter(|artifact| {
                let jar = artifact.jar_key();
                manifest_diff.added.contains(&jar) || manifest_diff.changed.contains(&jar)
            })
            .collect()
    };

    if !full_rebuild {
        // Added paths are deleted too, making a retry after a crashed run safe.
        for jar in manifest_diff
            .removed
            .iter()
            .chain(&manifest_diff.changed)
            .chain(&manifest_diff.added)
        {
            writer::delete_jar(&index_writer, &fields, jar);
        }
    }

    let processed = targets.len();
    let indexed: Vec<Result<usize>> = targets
        .par_iter()
        .map(|artifact| {
            writer::index_artifact(&index_writer, &fields, artifact).with_context(|| {
                format!(
                    "indexing {} ({})",
                    artifact.gav,
                    artifact.jar_path.display()
                )
            })
        })
        .collect();
    let mut symbols_indexed = 0;
    for result in indexed {
        symbols_indexed += result?;
    }

    if full_rebuild || processed > 0 || !manifest_diff.removed.is_empty() {
        index_writer.commit()?;
        compat::record_version(&index_dir)?;
    } else {
        drop(index_writer);
        // A classpath-only update needs no symbol commit. A newly created empty
        // index still needs its format marker for subsequent freshness checks.
        if !index_dir.join("version").exists() {
            let mut empty_writer = writer::create_writer(&open_result.index)?;
            empty_writer.commit()?;
            compat::record_version(&index_dir)?;
        }
    }

    // Publish the manifest only after all symbol mutations are committed.
    let manifest_json = serde_json::to_string_pretty(&current)?;
    atomic_write(&manifest_path, manifest_json.as_bytes())?;
    staleness::writer::update_markers(project_dir, export_dir.path())?;

    let mode = if full_rebuild {
        "full"
    } else if processed > 0 || !manifest_diff.removed.is_empty() {
        "incremental"
    } else {
        "up_to_date"
    };
    Ok(SyncOutput {
        mode: mode.to_string(),
        artifacts_processed: processed,
        symbols_indexed,
        failures: current.failures,
    })
}

/// Install default configuration, the exporter, and `.gitignore` idempotently.
pub fn install(project_dir: &Path) -> Result<()> {
    let surfer_dir = project_dir.join(".classpath-surfer");
    std::fs::create_dir_all(&surfer_dir)?;
    // 0.10.0 keeps exactly one normalized manifest. Remove both pre-0.10 files
    // even when the new index is already fresh and Gradle can be skipped.
    for legacy in ["classpath-manifest.json", "indexed-manifest.json"] {
        let path = surfer_dir.join(legacy);
        if path.exists() {
            std::fs::remove_file(path)?;
        }
    }
    let config_path = surfer_dir.join("config.json");
    if !config_path.exists() {
        Config::default().save(project_dir)?;
    }
    std::fs::write(
        surfer_dir.join("init-script.gradle"),
        init_script::INIT_SCRIPT,
    )?;

    let gitignore = project_dir.join(".gitignore");
    let entry = ".classpath-surfer/";
    let existing = std::fs::read_to_string(&gitignore).unwrap_or_default();
    if !existing.lines().any(|line| line.trim() == entry) {
        let mut updated = existing;
        if !updated.is_empty() && !updated.ends_with('\n') {
            updated.push('\n');
        }
        updated.push_str(entry);
        updated.push('\n');
        std::fs::write(gitignore, updated)?;
    }
    Ok(())
}

fn atomic_write(path: &Path, contents: &[u8]) -> Result<()> {
    let parent = path.parent().context("manifest path has no parent")?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(contents)?;
    temporary.persist(path)?;
    Ok(())
}
