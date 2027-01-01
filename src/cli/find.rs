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
        query: query.query,
        symbol_types: query.symbol_types,
        limit: query.limit,
        offset: query.offset,
        dependency: query.dependency,
        access_levels: query.access_levels,
        jars: Some(&jars),
        package: query.package,
    };
    let reader = IndexReader::open(&project_dir.join(".classpath-surfer/index"))?;
    let (results, total_matches, matched_gavs) = reader.search(&query_with_jars)?;
    let has_more = query.offset + results.len() < total_matches;
    Ok(SearchOutput {
        query: query.query.map(str::to_string),
        dependency: query.dependency.map(str::to_string),
        classpath: classpath.map(str::to_string),
        matched_gavs,
        total_matches,
        limit: query.limit,
        has_more,
        results,
    })
}
