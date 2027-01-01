//! Serializable command outputs and query parameters.

use serde::Serialize;

use super::{AccessLevel, SearchResult, SourceOrigin, SymbolKind};
use crate::manifest::ResolutionFailure;

/// Symbol search filters. The CLI exposes all fields except `offset`, `jars`,
/// and `package`; `jars` is derived from the selected manifest classpath.
#[derive(Debug)]
pub struct SearchQuery<'a> {
    /// Symbol name, exact FQN, or glob. `None` lists every symbol.
    pub query: Option<&'a str>,
    /// Symbol kinds to include; empty means every kind.
    pub symbol_types: &'a [SymbolKind],
    /// Maximum number of returned rows.
    pub limit: usize,
    /// Internal pagination offset retained for library callers and benchmarks.
    pub offset: usize,
    /// GAV glob filter.
    pub dependency: Option<&'a str>,
    /// Visibility levels to include; empty means every level.
    pub access_levels: &'a [AccessLevel],
    /// Exact JAR paths selected through the manifest.
    pub jars: Option<&'a [String]>,
    /// Internal package filter retained for library compatibility.
    pub package: Option<&'a str>,
}

impl<'a> SearchQuery<'a> {
    /// Construct a query with a 20-row limit and no filters.
    pub fn simple(query: &'a str) -> Self {
        Self {
            query: Some(query),
            symbol_types: &[],
            limit: 20,
            offset: 0,
            dependency: None,
            access_levels: &[],
            jars: None,
            package: None,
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
    /// Original symbol query.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Dependency filter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dependency: Option<String>,
    /// Exact classpath filter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classpath: Option<String>,
    /// GAVs matched by the dependency glob.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_gavs: Option<Vec<String>>,
    /// Total matches before limiting.
    pub total_matches: usize,
    /// Applied result limit.
    pub limit: usize,
    /// Whether more matches are available.
    pub has_more: bool,
    /// Deterministically ordered symbol rows.
    pub results: Vec<SearchResult>,
}

/// Structured output for `show`.
#[derive(Debug, Serialize)]
pub struct ShowOutput {
    /// Requested class or member FQN.
    pub fqn: String,
    /// Coordinates of the selected artifact.
    pub gav: String,
    /// Selected binary JAR.
    pub jar: String,
    /// Member name, or `None` for a class.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol_name: Option<String>,
    /// Source view.
    pub primary: SourceView,
    /// Optional secondary source view.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary: Option<SourceView>,
}

/// Visible source range metadata, omitted from JSON.
#[derive(Debug)]
pub struct FocusInfo {
    /// Target declaration line in the original source.
    pub symbol_line: usize,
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
    pub line_count: usize,
    /// Original source range used by the text renderer.
    #[serde(skip)]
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

/// Structured output for `deps`.
#[derive(Debug, Serialize)]
pub struct DepsOutput {
    /// Optional substring or glob query.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Exact classpath filter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classpath: Option<String>,
    /// Total matching artifacts before limiting.
    pub total_count: usize,
    /// Applied limit.
    pub limit: usize,
    /// Whether more artifacts are available.
    pub has_more: bool,
    /// Matching artifacts in stable GAV/JAR order.
    pub dependencies: Vec<DepInfo>,
}

/// A dependency artifact returned by `deps`.
#[derive(Debug, Serialize)]
pub struct DepInfo {
    /// Maven coordinates or local artifact identifier.
    pub gav: String,
    /// Binary JAR path, disambiguating classifiers and local files.
    pub jar: String,
    /// Number of indexed symbols from this JAR.
    pub symbol_count: usize,
}
