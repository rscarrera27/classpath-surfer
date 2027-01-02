use std::path::Path;

use anyhow::{Context, Result};
use tantivy::collector::DocSetCollector;
use tantivy::query::{AllQuery, BooleanQuery, Occur, RegexQuery, TermQuery};
use tantivy::schema::*;
use tantivy::{Index, ReloadPolicy};

use crate::error::CliError;
use crate::model::{
    AccessLevel, SearchQuery, SearchResult, SignatureDisplay, SourceLanguage, SymbolKind,
    glob_to_tantivy_regex,
};
use crate::parser::descriptor::parameter_suffix;

/// Read-only handle to the Tantivy symbol index.
pub struct IndexReader {
    index: Index,
    reader: tantivy::IndexReader,
}

impl IndexReader {
    /// Open an existing Tantivy index from `index_dir`.
    ///
    /// Returns an error if the index schema is missing required fields,
    /// indicating that the index was built with an older version and needs
    /// to be rebuilt via `classpath-surfer sync`.
    pub fn open(index_dir: &Path) -> Result<Self> {
        let index = Index::open_in_dir(index_dir)
            .with_context(|| format!("opening index at {}", index_dir.display()))?;

        // Validate schema compatibility
        let schema = index.schema();
        let missing: Vec<&str> = super::compat::REQUIRED_FIELDS
            .iter()
            .filter(|&&name| schema.get_field(name).is_err())
            .copied()
            .collect();
        if !missing.is_empty() {
            return Err(CliError::resource_not_found(
                "INDEX_OUTDATED",
                format!(
                    "Index schema is outdated (missing fields: {}). \
                     Run `classpath-surfer sync` to rebuild.",
                    missing.join(", ")
                ),
            )
            .with_suggested_command("classpath-surfer sync")
            .into());
        }

        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?;
        Ok(Self { index, reader })
    }

    /// Match parameter-free FQNs, then order by kind, reference, dependency and JAR.
    pub fn search(&self, sq: &SearchQuery<'_>) -> Result<(Vec<SearchResult>, usize)> {
        let schema = self.index.schema();
        let searcher = self.reader.searcher();
        let mut clauses = vec![(Occur::Must, fqn_query(&schema, sq.query)?)];
        if let Some(filter) = build_symbol_type_filter(&schema, sq.symbol_types) {
            clauses.push((Occur::Must, filter));
        }
        if let Some(filter) = build_access_level_filter(&schema, sq.access_levels) {
            clauses.push((Occur::Must, filter));
        }
        if let Some(dep) = sq.dependency {
            clauses.push((Occur::Must, pattern_query(schema.get_field("gav")?, dep)?));
        }
        if let Some(jars) = sq.jars {
            if jars.is_empty() {
                return Ok((vec![], 0));
            }
            clauses.push((Occur::Must, build_jar_filter(&schema, jars)?));
        }
        let combined = BooleanQuery::new(clauses);
        if sq.limit == 0 {
            return Ok((
                Vec::new(),
                searcher.search(&combined, &tantivy::collector::Count)?,
            ));
        }
        let mut addresses: Vec<_> = searcher
            .search(&combined, &DocSetCollector)?
            .into_iter()
            .collect();
        addresses.sort_unstable();
        let total = addresses.len();
        let compare = |a: &SearchResult, b: &SearchResult| {
            kind_order(&a.symbol_kind)
                .cmp(&kind_order(&b.symbol_kind))
                .then_with(|| a.fqn.cmp(&b.fqn))
                .then_with(|| a.gav.cmp(&b.gav))
                .then_with(|| a.jar.cmp(&b.jar))
                .then_with(|| a.descriptor.cmp(&b.descriptor))
        };
        // Keep only the best rows from each batch when browsing a large index.
        let batch = sq.limit.saturating_mul(2).max(512);
        let mut rows = Vec::with_capacity(addresses.len().min(batch));
        for address in addresses {
            let doc = searcher.doc(address)?;
            let row = doc_to_search_result(&schema, &doc)?;
            rows.push(row);
            if rows.len() == batch {
                rows.select_nth_unstable_by(sq.limit, compare);
                rows.truncate(sq.limit);
            }
        }
        if rows.len() > sq.limit {
            rows.select_nth_unstable_by(sq.limit, compare);
            rows.truncate(sq.limit);
        }
        rows.sort_unstable_by(compare);
        Ok((rows, total))
    }

    /// Return the total number of indexed symbol documents.
    pub fn count_symbols(&self) -> Result<usize> {
        let searcher = self.reader.searcher();
        let count = searcher.search(&AllQuery, &tantivy::collector::Count)?;
        Ok(count)
    }
}

/// Match the entire literal or glob, without tokenization or query syntax.
fn pattern_query(field: Field, pattern: &str) -> Result<Box<dyn tantivy::query::Query>> {
    if pattern.contains(['*', '?']) {
        Ok(Box::new(RegexQuery::from_pattern(
            &glob_to_tantivy_regex(pattern),
            field,
        )?))
    } else {
        Ok(Box::new(TermQuery::new(
            tantivy::Term::from_field_text(field, pattern),
            IndexRecordOption::Basic,
        )))
    }
}

fn fqn_query(schema: &Schema, query: Option<&str>) -> Result<Box<dyn tantivy::query::Query>> {
    match query {
        None | Some("*") => Ok(Box::new(AllQuery)),
        // A leading wildcard with a literal suffix becomes an indexed prefix.
        Some(pattern) if pattern.starts_with(['*', '?']) && !pattern.ends_with(['*', '?']) => {
            pattern_query(
                schema.get_field("fqn_rev")?,
                &pattern.chars().rev().collect::<String>(),
            )
        }
        Some(pattern) => pattern_query(schema.get_field("fqn")?, pattern),
    }
}

/// Build a symbol type filter from a slice of [`SymbolKind`] values.
///
/// Returns `None` when `symbol_types` is empty (no filtering needed).
fn build_symbol_type_filter(
    schema: &Schema,
    symbol_types: &[SymbolKind],
) -> Option<Box<dyn tantivy::query::Query>> {
    if symbol_types.is_empty() {
        return None;
    }

    let kind_field = schema.get_field("symbol_kind").unwrap();

    if symbol_types.len() == 1 {
        Some(Box::new(TermQuery::new(
            tantivy::Term::from_field_text(kind_field, symbol_types[0].as_str()),
            IndexRecordOption::Basic,
        )))
    } else {
        let type_clauses: Vec<(Occur, Box<dyn tantivy::query::Query>)> = symbol_types
            .iter()
            .map(|t| {
                (
                    Occur::Should,
                    Box::new(TermQuery::new(
                        tantivy::Term::from_field_text(kind_field, t.as_str()),
                        IndexRecordOption::Basic,
                    )) as Box<dyn tantivy::query::Query>,
                )
            })
            .collect();
        Some(Box::new(BooleanQuery::new(type_clauses)))
    }
}

/// Build an access level filter from a slice of [`AccessLevel`] values.
///
/// Returns `None` when `access_levels` is empty or contains [`AccessLevel::All`].
fn build_access_level_filter(
    schema: &Schema,
    access_levels: &[AccessLevel],
) -> Option<Box<dyn tantivy::query::Query>> {
    // Collect only concrete levels (skip All)
    let terms: Vec<&str> = access_levels
        .iter()
        .filter_map(|l| l.as_index_str())
        .collect();

    if terms.is_empty() {
        return None;
    }

    let al_field = schema.get_field("access_level").unwrap();
    let level_clauses: Vec<(Occur, Box<dyn tantivy::query::Query>)> = terms
        .iter()
        .map(|&level| {
            (
                Occur::Should,
                Box::new(TermQuery::new(
                    tantivy::Term::from_field_text(al_field, level),
                    IndexRecordOption::Basic,
                )) as Box<dyn tantivy::query::Query>,
            )
        })
        .collect();
    Some(Box::new(BooleanQuery::new(level_clauses)))
}

fn build_jar_filter(schema: &Schema, jars: &[String]) -> Result<Box<dyn tantivy::query::Query>> {
    let field = schema.get_field("jar")?;
    let clauses = jars
        .iter()
        .map(|jar| {
            (
                Occur::Should,
                Box::new(TermQuery::new(
                    tantivy::Term::from_field_text(field, jar),
                    IndexRecordOption::Basic,
                )) as Box<dyn tantivy::query::Query>,
            )
        })
        .collect();
    Ok(Box::new(BooleanQuery::new(clauses)))
}

fn kind_order(kind: &SymbolKind) -> u8 {
    match kind {
        SymbolKind::Class => 0,
        SymbolKind::Method => 1,
        SymbolKind::Field => 2,
    }
}

fn doc_to_search_result(schema: &Schema, doc: &tantivy::TantivyDocument) -> Result<SearchResult> {
    let get_text = |field_name: &str| -> String {
        schema
            .get_field(field_name)
            .ok()
            .and_then(|field| doc.get_first(field))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };

    let kind_str = get_text("symbol_kind");
    let symbol_kind = match kind_str.as_str() {
        "class" => SymbolKind::Class,
        "method" => SymbolKind::Method,
        "field" => SymbolKind::Field,
        _ => SymbolKind::Class,
    };

    let source = get_text("source");

    let source_language = match get_text("source_language").as_str() {
        "java" => Some(SourceLanguage::Java),
        "kotlin" => Some(SourceLanguage::Kotlin),
        "scala" => Some(SourceLanguage::Scala),
        "groovy" => Some(SourceLanguage::Groovy),
        "clojure" => Some(SourceLanguage::Clojure),
        "unknown" => Some(SourceLanguage::Unknown),
        _ => None,
    };

    let kt_sig = get_text("signature_kotlin");
    let kotlin = if kt_sig.is_empty() {
        None
    } else {
        Some(kt_sig)
    };

    let mut fqn = get_text("fqn");
    let simple_name = fqn.rsplit(['#', '.']).next().unwrap().to_owned();
    let descriptor = get_text("descriptor");
    if symbol_kind == SymbolKind::Method {
        fqn.push_str(&parameter_suffix(&descriptor)?);
    }
    Ok(SearchResult {
        classpaths: Vec::new(),
        source_jar: None,
        source_path: get_text("source_path"),
        gav: get_text("gav"),
        jar: get_text("jar"),
        symbol_kind,
        fqn,
        simple_name,
        descriptor,
        signature: SignatureDisplay {
            java: get_text("signature_java"),
            kotlin,
        },
        access_flags: get_text("access_flags"),
        source,
        source_language,
    })
}
