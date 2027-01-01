//! Index format and schema compatibility.

use std::path::Path;

/// Increment when existing documents or exported classpaths must be rebuilt.
/// This includes exporter/parser/indexer behavior changes even when the schema is
/// unchanged. Independent of the package version; releases before versioning have
/// no marker.
pub const INDEX_VERSION: u32 = 3;

/// Missing or invalid markers require a full rebuild.
pub(crate) fn stored_version(index_dir: &Path) -> std::io::Result<Option<u32>> {
    if !index_dir.join("meta.json").try_exists()? {
        return Ok(None);
    }
    match std::fs::read(index_dir.join("version")) {
        Ok(bytes) => Ok(std::str::from_utf8(&bytes)
            .ok()
            .and_then(|s| s.trim().parse().ok())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub(crate) fn record_version(index_dir: &Path) -> std::io::Result<()> {
    std::fs::write(index_dir.join("version"), INDEX_VERSION.to_string())
}

/// Required field names for schema compatibility validation.
///
/// When new fields are added to the schema, append them here.
/// Both `open_or_create_index` and `IndexReader::open` use this list
/// to detect outdated indexes that need rebuilding.
pub const REQUIRED_FIELDS: &[&str] = &[
    "gav",
    "jar",
    "symbol_kind",
    "fqn",
    "simple_name",
    "name_parts",
    "signature_java",
    "signature_kotlin",
    "access_flags",
    "access_level",
    "source",
    "source_language",
    "simple_name_rev",
    "package_rev",
];
