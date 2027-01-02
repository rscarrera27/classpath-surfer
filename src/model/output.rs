//! Serializable command outputs and query parameters.

use serde::Serialize;

use super::{AccessLevel, SearchResult, SourceOrigin, SymbolKind};
use crate::manifest::ResolutionFailure;

/// Case-sensitive FQN filters scoped to the selected classpath.
#[derive(Debug)]
pub struct SearchQuery<'a> {
    /// Parameter-free FQN or glob. `None` lists every symbol.
    pub query: Option<&'a str>,
    /// Symbol kinds to include; empty means every kind.
    pub symbol_types: &'a [SymbolKind],
    /// Maximum number of returned rows.
    pub limit: usize,
    /// GAV glob filter.
    pub dependency: Option<&'a str>,
    /// Visibility levels to include; empty means every level.
    pub access_levels: &'a [AccessLevel],
    /// Exact JAR paths selected through the manifest.
    pub jars: Option<&'a [String]>,
}

impl<'a> SearchQuery<'a> {
    /// Construct a query with a 20-row limit and no filters.
    pub fn simple(query: &'a str) -> Self {
        Self {
            query: Some(query),
            symbol_types: &[],
            limit: 20,
            dependency: None,
            access_levels: &[],
            jars: None,
        }
    }

    /// Construct a query restricted to specific symbol kinds.
    pub fn with_types(query: &'a str, symbol_types: &'a [SymbolKind]) -> Self {
        Self {
            symbol_types,
            ..Self::simple(query)
        }
    }
}

/// Structured output for `find`.
#[derive(Debug, Serialize)]
pub struct SearchOutput {
    /// Total matches before limiting.
    pub total_matches: usize,
    /// Whether more matches are available.
    pub has_more: bool,
    /// One row per matched symbol in search order.
    pub results: Vec<SearchResult>,
}

/// Structured output for `show`.
#[derive(Debug, Serialize)]
pub struct ShowOutput {
    /// Resolved class or member reference including method parameters.
    #[serde(rename = "symbol")]
    pub fqn: String,
    /// Coordinates of the selected artifact.
    pub gav: String,
    /// Exact classpath used to select the source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classpath: Option<String>,
    /// Source text and origin.
    #[serde(flatten)]
    pub view: SourceView,
}

/// One-based line numbers in the original source.
#[derive(Debug, Serialize)]
pub struct FocusInfo {
    /// Estimated symbol location in the original source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_line: Option<usize>,
    /// First visible 1-based line.
    pub start_line: usize,
    /// Last visible 1-based line, inclusive.
    pub end_line: usize,
    /// Total original source lines.
    pub total_lines: usize,
}

/// A source-code view within [`ShowOutput`].
#[derive(Debug, Serialize)]
pub struct SourceView {
    /// Visible source content.
    pub content: String,
    /// Source language.
    pub language: String,
    /// Source origin metadata.
    #[serde(flatten)]
    pub source: SourceOrigin,
    /// Number of visible lines.
    #[serde(skip)]
    pub line_count: usize,
    /// Source excerpt location. Absent for full files without a reliable location.
    #[serde(flatten)]
    pub focus: Option<FocusInfo>,
}

/// Structured output for `sync`.
#[derive(Debug, Serialize)]
pub struct SyncOutput {
    /// `full`, `incremental`, or `up_to_date`.
    pub mode: String,
    /// Number of JARs indexed in this invocation.
    pub artifacts_processed: usize,
    /// Number of symbols added in this invocation.
    pub symbols_indexed: usize,
    /// Gradle classpath resolution failures recorded in the new manifest.
    pub failures: Vec<ResolutionFailure>,
}
