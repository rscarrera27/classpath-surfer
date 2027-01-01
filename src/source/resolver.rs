//! Source extraction from a specifically selected binary artifact.

use std::path::Path;

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};

use crate::error::CliError;
use crate::manifest::ArtifactInfo;
use crate::model::{ResolvedSource, SourceProvider};
use crate::parser::{classfile, jar};
use crate::source::decompiler::Decompiler;

/// Resolve source from the artifact selected by `show` after ambiguity checks.
pub fn resolve_source(
    fqn: &str,
    project_dir: &Path,
    artifact: &ArtifactInfo,
    decompiler: Decompiler,
    decompiler_jar: Option<&Path>,
    no_decompile: bool,
) -> Result<ResolvedSource> {
    let class_path = fqn_to_class_path(fqn);
    if let Some(source_jar) = &artifact.source_jar_path
        && source_jar.exists()
    {
        let source_file_name = jar::extract_entry(&artifact.jar_path, &class_path)
            .ok()
            .and_then(|bytes| classfile::source_file_name_from_bytes(&bytes));
        let package = classfile::package_from_fqn(fqn);
        if let Some(source_file_name) = source_file_name {
            let table = jar::build_source_table(source_jar)?;
            if let Some(entry) = table.get(&(package, source_file_name)) {
                let bytes = jar::extract_entry(source_jar, &entry.path)?;
                return Ok(ResolvedSource {
                    gav: artifact.gav.clone(),
                    primary: SourceProvider::SourceJar {
                        content: String::from_utf8_lossy(&bytes).into_owned(),
                        path: entry.path.clone(),
                        language: entry.language,
                    },
                    secondary: None,
                });
            }
        }
    }

    if no_decompile {
        return Err(CliError::resource_not_found(
            "NO_SOURCE",
            format!("No matching source found for '{fqn}'. To enable decompilation, set `no_decompile` to false in .classpath-surfer/config.json."),
        )
        .into());
    }
    let content = decompile_cached(
        project_dir,
        artifact,
        fqn,
        decompiler,
        decompiler_jar,
        || jar::extract_entry(&artifact.jar_path, &class_path),
    )?;
    Ok(ResolvedSource {
        gav: artifact.gav.clone(),
        primary: SourceProvider::Decompiler { content },
        secondary: None,
    })
}

fn decompile_cached(
    project_dir: &Path,
    artifact: &ArtifactInfo,
    fqn: &str,
    decompiler: Decompiler,
    decompiler_jar: Option<&Path>,
    load_class_bytes: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<String> {
    let cache_dir = project_dir.join(".classpath-surfer/decompile-cache");
    let key = format!("{}:{fqn}:{decompiler}", artifact.jar_key());
    let cache_file = cache_dir.join(format!(
        "{}.java",
        hex::encode(Sha256::digest(key.as_bytes()))
    ));
    if let Ok(content) = std::fs::read_to_string(&cache_file) {
        return Ok(content);
    }
    let bytes = load_class_bytes().with_context(|| format!("extracting class bytes for {fqn}"))?;
    let content = super::decompiler::decompile(&bytes, decompiler, decompiler_jar)?;
    if std::fs::create_dir_all(&cache_dir).is_ok() {
        let _ = std::fs::write(cache_file, &content);
    }
    Ok(content)
}

/// Convert a fully qualified class name to its classfile entry path.
pub fn fqn_to_class_path(fqn: &str) -> String {
    format!("{}.class", fqn.replace('.', "/"))
}
