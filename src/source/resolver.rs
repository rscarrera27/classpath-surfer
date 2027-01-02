//! Source extraction from a specifically selected binary artifact.

use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use sha2::{Digest, Sha256};

use crate::error::CliError;
use crate::manifest::ArtifactInfo;
use crate::model::{SourceLanguage, SourceProvider};
use crate::parser::jar;
use crate::source::decompiler::Decompiler;

/// Resolve source from the artifact selected by `show` after ambiguity checks.
pub fn resolve_source(
    fqn: &str,
    project_dir: &Path,
    artifact: &ArtifactInfo,
    source_path: &str,
    decompiler: Decompiler,
    decompiler_jar: Option<&Path>,
    no_decompile: bool,
) -> Result<SourceProvider> {
    if !source_path.is_empty()
        && let Some(source_jar) = &artifact.source_jar_path
        && source_jar.is_file()
    {
        let bytes = jar::extract_entry(source_jar, source_path)
            .context("reading indexed source entry; run `classpath-surfer sync --rebuild` if the JAR changed")?;
        return Ok(SourceProvider::SourceJar {
            content: String::from_utf8_lossy(&bytes).into_owned(),
            path: source_path.to_owned(),
            language: jar::language_from_extension(source_path).unwrap_or(SourceLanguage::Unknown),
        });
    }

    if no_decompile {
        return Err(CliError::resource_not_found(
            "NO_SOURCE",
            format!("No matching source found for '{fqn}'. To enable decompilation, set `no_decompile` to false in .classpath-surfer/config.json."),
        )
        .into());
    }
    let tool = super::decompiler::resolve_jar(decompiler, decompiler_jar)?;
    let bytes = jar::extract_entry(&artifact.jar_path, &fqn_to_class_path(fqn))?;
    let content = decompile_cached(
        project_dir,
        artifact,
        fqn,
        decompiler,
        &tool,
        &bytes,
        || super::decompiler::decompile(&bytes, decompiler, Some(&tool)),
    )?;
    Ok(SourceProvider::Decompiler { content })
}

const CACHE: &str = ".classpath-surfer/decompile-cache";

fn jar_id(artifact: &ArtifactInfo) -> String {
    hex::encode(Sha256::digest(artifact.jar_key()))
}

// One atomic cache entry per artifact, class and backend. The header validates
// actual inputs, including replacements at the same path with unchanged size.
fn decompile_cached(
    project_dir: &Path,
    artifact: &ArtifactInfo,
    fqn: &str,
    decompiler: Decompiler,
    tool: &Path,
    bytes: &[u8],
    generate: impl FnOnce() -> Result<String>,
) -> Result<String> {
    let dir = project_dir.join(CACHE);
    let class = hex::encode(Sha256::digest(format!("{fqn}:{decompiler}")));
    let file = dir.join(format!("{}-{class}.cache", jar_id(artifact)));
    let mut hash = Sha256::new();
    hash.update(Sha256::digest(bytes));
    std::io::copy(&mut std::fs::File::open(tool)?, &mut hash)?;
    let version = hex::encode(hash.finalize());
    if let Ok(cached) = std::fs::read_to_string(&file)
        && let Some((header, content)) = cached.split_once('\n')
        && header == version
    {
        return Ok(content.to_owned());
    }
    let content = generate()?;
    // A read-only cache must not prevent viewing the generated source.
    if std::fs::create_dir_all(&dir).is_ok()
        && let Ok(mut temp) = tempfile::NamedTempFile::new_in(&dir)
        && writeln!(temp, "{version}").is_ok()
        && temp.write_all(content.as_bytes()).is_ok()
    {
        let _ = temp.persist(file);
    }
    Ok(content)
}

/// Only prune files matching our current or legacy cache naming scheme.
pub(crate) fn prune_cache<'a>(
    project: &Path,
    keep: impl Iterator<Item = &'a ArtifactInfo>,
) -> Result<()> {
    let dir = project.join(CACHE);
    if !dir.is_dir() || dir.is_symlink() {
        return Ok(());
    }
    let retained: std::collections::HashSet<_> = keep.map(jar_id).collect();
    let digest = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let legacy = name.strip_suffix(".java").is_some_and(digest);
        let obsolete = name
            .strip_suffix(".cache")
            .and_then(|s| s.split_once('-'))
            .is_some_and(|(jar, class)| digest(jar) && digest(class) && !retained.contains(jar));
        if (legacy || obsolete) && entry.file_type()?.is_file() {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Convert a fully qualified class name to its classfile entry path.
pub fn fqn_to_class_path(fqn: &str) -> String {
    format!("{}.class", fqn.replace('.', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_verifies_class_and_decompiler_bytes_and_prunes_obsolete_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let tool = root.join("tool.jar");
        std::fs::write(&tool, b"v1").unwrap();
        let artifact = ArtifactInfo {
            jar_path: root.join("same.jar"),
            gav: "local:same.jar".into(),
            source_jar_path: None,
            local: true,
            modified: None,
            size: None,
        };
        let lookup = |bytes: &[u8], generated: &str| {
            decompile_cached(
                root,
                &artifact,
                "pkg.Class",
                Decompiler::Cfr,
                &tool,
                bytes,
                || Ok(generated.to_string()),
            )
            .unwrap()
        };
        assert_eq!(lookup(b"A", "first"), "first");
        assert_eq!(lookup(b"A", "unused"), "first");
        assert_eq!(lookup(b"B", "second"), "second");
        std::fs::write(&tool, b"v2").unwrap();
        assert_eq!(lookup(b"B", "third"), "third");
        let dir = root.join(CACHE);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let legacy = dir.join(format!("{}.java", "a".repeat(64)));
        std::fs::write(&legacy, "legacy").unwrap();
        let other = dir.join("Example.java");
        std::fs::write(&other, "other").unwrap();
        prune_cache(root, std::iter::once(&artifact)).unwrap();
        assert!(!legacy.exists());
        assert_eq!(lookup(b"B", "unused"), "third");
        prune_cache(root, std::iter::empty()).unwrap();
        assert!(other.exists());
        assert_eq!(lookup(b"B", "rebuilt"), "rebuilt");
    }
}
