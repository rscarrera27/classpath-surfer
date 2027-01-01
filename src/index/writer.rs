//! Index creation and JAR-level symbol insertion/deletion.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};
use rayon::prelude::*;
use tantivy::schema::*;
use tantivy::{Index, IndexWriter, doc};

use crate::manifest::ArtifactInfo;
use crate::model::SymbolDoc;
use crate::parser::{classfile, jar};

use super::schema::build_schema;

const HEAP_SIZE: usize = 50_000_000;

/// Cached handles for all symbol fields.
pub struct SchemaFields {
    /// Maven coordinates or local artifact identifier.
    pub gav: Field,
    /// Originating binary JAR path.
    pub jar: Field,
    /// Symbol kind.
    pub symbol_kind: Field,
    /// Fully qualified symbol name.
    pub fqn: Field,
    /// Java package.
    pub package: Field,
    /// Class name.
    pub class_name: Field,
    /// Unqualified symbol name.
    pub simple_name: Field,
    /// CamelCase-split search tokens.
    pub name_parts: Field,
    /// Reversed simple name.
    pub simple_name_rev: Field,
    /// Reversed package.
    pub package_rev: Field,
    /// JVM descriptor.
    pub descriptor: Field,
    /// Java signature.
    pub signature_java: Field,
    /// Kotlin signature.
    pub signature_kotlin: Field,
    /// Access modifier flags.
    pub access_flags: Field,
    /// Visibility level.
    pub access_level: Field,
    /// Source origin tag.
    pub source: Field,
    /// Path inside a source JAR.
    pub source_path: Field,
    /// Original source language.
    pub source_language: Field,
    /// Original source file name.
    pub source_file_name: Field,
}

impl SchemaFields {
    /// Resolve all field handles from a schema.
    pub fn new(schema: &Schema) -> Self {
        Self {
            gav: schema.get_field("gav").unwrap(),
            jar: schema.get_field("jar").unwrap(),
            symbol_kind: schema.get_field("symbol_kind").unwrap(),
            fqn: schema.get_field("fqn").unwrap(),
            package: schema.get_field("package").unwrap(),
            class_name: schema.get_field("class_name").unwrap(),
            simple_name: schema.get_field("simple_name").unwrap(),
            name_parts: schema.get_field("name_parts").unwrap(),
            simple_name_rev: schema.get_field("simple_name_rev").unwrap(),
            package_rev: schema.get_field("package_rev").unwrap(),
            descriptor: schema.get_field("descriptor").unwrap(),
            signature_java: schema.get_field("signature_java").unwrap(),
            signature_kotlin: schema.get_field("signature_kotlin").unwrap(),
            access_flags: schema.get_field("access_flags").unwrap(),
            access_level: schema.get_field("access_level").unwrap(),
            source: schema.get_field("source").unwrap(),
            source_path: schema.get_field("source_path").unwrap(),
            source_language: schema.get_field("source_language").unwrap(),
            source_file_name: schema.get_field("source_file_name").unwrap(),
        }
    }
}

/// Result of opening or creating an index.
pub struct OpenIndexResult {
    /// Opened index.
    pub index: Index,
    /// Whether an incompatible schema was replaced.
    pub schema_rebuilt: bool,
}

/// Open an index or create one with the current schema.
pub fn open_or_create_index(index_dir: &Path) -> Result<OpenIndexResult> {
    std::fs::create_dir_all(index_dir)?;
    let schema = build_schema();
    if index_dir.join("meta.json").exists() {
        let existing = Index::open_in_dir(index_dir).with_context(|| "opening existing index")?;
        if is_schema_compatible(&existing.schema()) {
            return Ok(OpenIndexResult {
                index: existing,
                schema_rebuilt: false,
            });
        }
        eprintln!("Index schema outdated, rebuilding...");
        drop(existing);
        std::fs::remove_dir_all(index_dir)?;
        std::fs::create_dir_all(index_dir)?;
        let index = Index::create_in_dir(index_dir, schema)?;
        return Ok(OpenIndexResult {
            index,
            schema_rebuilt: true,
        });
    }
    Ok(OpenIndexResult {
        index: Index::create_in_dir(index_dir, schema)?,
        schema_rebuilt: false,
    })
}

/// Return whether an on-disk index has every required field.
pub fn is_index_schema_current(index_dir: &Path) -> bool {
    index_dir.join("meta.json").exists()
        && Index::open_in_dir(index_dir)
            .map(|index| is_schema_compatible(&index.schema()))
            .unwrap_or(false)
}

fn is_schema_compatible(schema: &Schema) -> bool {
    super::compat::REQUIRED_FIELDS
        .iter()
        .all(|name| schema.get_field(name).is_ok())
}

/// Queue deletion of every symbol originating from a JAR.
pub fn delete_jar(writer: &IndexWriter, fields: &SchemaFields, jar: &str) {
    writer.delete_term(tantivy::Term::from_field_text(fields.jar, jar));
}

/// Index every class, method, and field from one binary JAR.
pub fn index_artifact(
    writer: &IndexWriter,
    fields: &SchemaFields,
    artifact: &ArtifactInfo,
) -> Result<usize> {
    let dep_has_source = artifact
        .source_jar_path
        .as_ref()
        .is_some_and(|path| path.exists());
    let source_table = if dep_has_source {
        jar::build_source_table(artifact.source_jar_path.as_ref().unwrap()).unwrap_or_default()
    } else {
        jar::SourceTable::new()
    };
    let class_files = jar::collect_class_files(&artifact.jar_path)?;
    let count = AtomicUsize::new(0);

    class_files
        .par_iter()
        .for_each(|(class_path, class_bytes)| {
            let symbols = match classfile::extract_symbols(class_bytes, &artifact.gav) {
                Ok(symbols) => symbols,
                Err(error) => {
                    eprintln!("warning: failed to parse {class_path}: {error}");
                    return;
                }
            };
            for mut symbol in symbols {
                if dep_has_source && let Some(source_file_name) = symbol.source.source_file_name() {
                    let key = (symbol.package.clone(), source_file_name.to_string());
                    if let Some(entry) = source_table.get(&key) {
                        symbol.source = symbol.source.with_source_jar(entry.path.clone());
                    }
                }
                if let Err(error) = add_symbol_doc(writer, fields, &symbol, &artifact.jar_key()) {
                    eprintln!("warning: failed to add symbol {}: {error}", symbol.fqn);
                } else {
                    count.fetch_add(1, Ordering::Relaxed);
                }
            }
        });
    Ok(count.load(Ordering::Relaxed))
}

fn add_symbol_doc(
    writer: &IndexWriter,
    fields: &SchemaFields,
    symbol: &SymbolDoc,
    jar: &str,
) -> Result<()> {
    let language = symbol
        .source
        .source_language()
        .map(|language| language.to_string())
        .unwrap_or_default();
    writer.add_document(doc!(
        fields.gav => symbol.gav.as_str(),
        fields.jar => jar,
        fields.symbol_kind => symbol.symbol_kind.as_str(),
        fields.fqn => symbol.fqn.as_str(),
        fields.package => symbol.package.as_str(),
        fields.class_name => symbol.class_name.as_str(),
        fields.simple_name => symbol.simple_name.as_str(),
        fields.name_parts => symbol.name_parts.as_str(),
        fields.simple_name_rev => crate::model::reverse_str(&symbol.simple_name),
        fields.package_rev => crate::model::reverse_str(&symbol.package),
        fields.descriptor => symbol.descriptor.as_str(),
        fields.signature_java => symbol.signature.java.as_str(),
        fields.signature_kotlin => symbol.signature.kotlin.as_deref().unwrap_or(""),
        fields.access_flags => symbol.access_flags.as_str(),
        fields.access_level => symbol.access_level.as_str(),
        fields.source => symbol.source.as_str(),
        fields.source_path => symbol.source.source_path().unwrap_or(""),
        fields.source_language => language.as_str(),
        fields.source_file_name => symbol.source.source_file_name().unwrap_or(""),
    ))?;
    Ok(())
}

/// Create a writer with the shared heap budget.
pub fn create_writer(index: &Index) -> Result<IndexWriter> {
    index
        .writer(HEAP_SIZE)
        .with_context(|| "creating index writer")
}
