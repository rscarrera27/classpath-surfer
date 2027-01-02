//! Handler for `find`.

use std::path::Path;

use anyhow::Result;

use crate::index::reader::IndexReader;
use crate::model::{SearchOutput, SearchQuery};

/// Find symbols after narrowing the index through an optional exact classpath.
pub fn run(
    project_dir: &Path,
    query: &SearchQuery<'_>,
    classpath: Option<&str>,
) -> Result<SearchOutput> {
    let manifest = super::require_manifest(project_dir)?;
    let jars = super::selected_jars(&manifest, classpath)?;
    let query_with_jars = SearchQuery {
        jars: Some(&jars),
        ..*query
    };
    let reader = IndexReader::open(&project_dir.join(".classpath-surfer/index"))?;
    let (mut results, total_matches) = reader.search(&query_with_jars)?;
    // Populate metadata once per returned JAR without changing the reader's ordering.
    let mut by_jar = std::collections::HashMap::<String, Vec<usize>>::new();
    for (position, row) in results.iter().enumerate() {
        by_jar.entry(row.jar.clone()).or_default().push(position);
    }
    for (index, artifact) in manifest.artifacts.iter().enumerate() {
        let Some(positions) = by_jar.remove(&artifact.jar_key()) else {
            continue;
        };
        let classpaths: Vec<_> = manifest
            .classpaths
            .iter()
            .filter(|(name, ids)| {
                classpath.is_none_or(|cp| cp == name.as_str()) && ids.contains(&index)
            })
            .map(|(name, _)| name.clone())
            .collect();
        let source_jar = artifact
            .source_jar_path
            .as_ref()
            .filter(|path| path.is_file());
        for position in positions {
            let row = &mut results[position];
            row.classpaths.clone_from(&classpaths);
            row.source_jar = source_jar.cloned();
            if row.source_jar.is_none() {
                row.source_path.clear();
            }
        }
    }
    Ok(SearchOutput {
        total_matches,
        has_more: results.len() < total_matches,
        results,
    })
}
