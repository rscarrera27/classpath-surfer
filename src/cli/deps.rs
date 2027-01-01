//! Handler for `deps`.

use std::path::Path;

use anyhow::Result;

use crate::index::reader::IndexReader;
use crate::model::{DepInfo, DepsOutput};

/// List dependency artifacts by GAV substring/glob and exact classpath.
pub fn run(
    project_dir: &Path,
    query: Option<&str>,
    classpath: Option<&str>,
    limit: usize,
) -> Result<DepsOutput> {
    let manifest = super::require_manifest(project_dir)?;
    let mut artifacts = manifest.selected_artifacts(classpath)?;
    artifacts.sort_by(|a, b| (&a.gav, &a.jar_path).cmp(&(&b.gav, &b.jar_path)));
    artifacts.retain(|artifact| {
        query.is_none_or(|pattern| {
            if pattern.contains('*') || pattern.contains('?') {
                crate::model::matches_glob_pattern(&artifact.gav, pattern)
            } else {
                artifact.gav.contains(pattern)
            }
        })
    });

    let total_count = artifacts.len();
    let reader = IndexReader::open(&project_dir.join(".classpath-surfer/index"))?;
    let mut dependencies = Vec::with_capacity(artifacts.len().min(limit));
    for artifact in artifacts.into_iter().take(limit) {
        let jar = artifact.jar_key();
        dependencies.push(DepInfo {
            gav: artifact.gav.clone(),
            symbol_count: reader.count_symbols_for_jar(&jar)?,
            jar,
        });
    }
    Ok(DepsOutput {
        query: query.map(str::to_string),
        classpath: classpath.map(str::to_string),
        total_count,
        limit,
        has_more: dependencies.len() < total_count,
        dependencies,
    })
}
