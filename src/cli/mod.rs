//! Handlers for the four agent-first commands: `find`, `show`, `deps`, and `sync`.

use std::path::Path;

use anyhow::Result;

use crate::error::CliError;
use crate::manifest::ClasspathManifest;
use crate::staleness;

/// List dependency artifacts.
pub mod deps;
/// Find symbols.
pub mod find;
/// Text renderers.
pub mod render;
/// Show source from a uniquely selected artifact.
pub mod show;
/// Resolve classpaths and synchronize the index.
pub mod sync;

/// Require a present index with a compatible format version without starting Gradle.
pub fn require_index(project_dir: &Path) -> Result<()> {
    let index_dir = project_dir.join(".classpath-surfer/index");
    if !index_dir.join("meta.json").exists() {
        return Err(sync_required("INDEX_NOT_FOUND", "No index found."));
    }
    let version = crate::index::compat::stored_version(&index_dir)?;
    if version != Some(crate::index::compat::INDEX_VERSION) {
        return Err(sync_required(
            "INDEX_OUTDATED",
            format!(
                "Index format {} is required.",
                crate::index::compat::INDEX_VERSION
            ),
        ));
    }
    Ok(())
}

/// Load the saved manifest and report possible staleness without starting Gradle.
pub fn require_manifest(project_dir: &Path) -> Result<ClasspathManifest> {
    require_index(project_dir)?;
    let path = project_dir
        .join(".classpath-surfer")
        .join(crate::manifest::MANIFEST_FILE);
    if !path.exists() {
        return Err(sync_required(
            "INDEX_NOT_FOUND",
            "No classpath manifest found.",
        ));
    }
    let manifest = ClasspathManifest::load(project_dir).map_err(|error| {
        sync_required(
            "INVALID_MANIFEST",
            format!("Cannot load {}: {error:#}.", path.display()),
        )
    })?;
    match staleness::dependencies_changed(project_dir, &manifest) {
        Ok(false) => {}
        Ok(true) => eprintln!(
            "warning: The index may be stale. Using the last synced index. Run `classpath-surfer sync` to refresh it."
        ),
        Err(error) => eprintln!(
            "warning: Cannot check index freshness: {error:#}. Using the last synced index. Run `classpath-surfer sync` to refresh it."
        ),
    }
    Ok(manifest)
}

/// Resolve exact JAR filters through manifest classpath membership.
pub fn selected_jars(manifest: &ClasspathManifest, classpath: Option<&str>) -> Result<Vec<String>> {
    Ok(manifest
        .selected_artifacts(classpath)?
        .into_iter()
        .map(|artifact| artifact.jar_key())
        .collect())
}

fn sync_required(code: &'static str, message: impl Into<String>) -> anyhow::Error {
    CliError::resource_not_found(
        code,
        format!("{} Run `classpath-surfer sync`.", message.into()),
    )
    .with_suggested_command("classpath-surfer sync")
    .into()
}
