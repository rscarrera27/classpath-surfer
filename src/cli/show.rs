//! Unambiguous symbol selection and source display.

use std::path::Path;

use anyhow::Result;

use crate::error::CliError;
use crate::index::reader::IndexReader;
use crate::manifest::{ArtifactInfo, ClasspathManifest};
use crate::model::{
    FocusInfo, SearchQuery, SearchResult, ShowOutput, SourceOrigin, SourceProvider, SourceView,
    SymbolKind,
};
use crate::parser::jar;
use crate::source::decompiler::Decompiler;
use crate::source::{locator, resolver};

/// Options for `show`.
pub struct ShowOptions<'a> {
    /// Exact FQN, optionally qualified by parameters or a JVM descriptor.
    pub fqn: &'a str,
    /// Exact Gradle classpath filter.
    pub classpath: Option<&'a str>,
    /// Exact artifact coordinate.
    pub gav: &'a str,
    /// Optional inclusive one-based source range.
    pub lines: Option<(usize, usize)>,
    /// Configured decompiler.
    pub decompiler: Decompiler,
    /// Optional decompiler JAR from config.
    pub decompiler_jar: Option<&'a Path>,
    /// Disable decompilation from config.
    pub no_decompile: bool,
}

/// Split the parameter-free index key from the optional exact selector.
fn reference_key(reference: &str) -> Result<&str> {
    if reference.contains(['*', '?']) {
        return Err(CliError::usage(
            "INVALID_SHOW_REFERENCE",
            format!(
                "show requires an exact FQN. Use `classpath-surfer find {}` to search for symbols.",
                shell_arg(reference)
            ),
        )
        .into());
    }
    let key = reference.split(['(', ':']).next().unwrap();
    let suffix = &reference[key.len()..];
    let invalid = || {
        CliError::usage(
            "INVALID_SHOW_REFERENCE",
            "Expected a class or Class#member, optionally followed by parameter types, e.g. 'a.b.User#setName(java.lang.String)'.",
        )
    };
    if key.is_empty()
        || key.contains(')')
        || key.starts_with('#')
        || key.ends_with('#')
        || key.matches('#').count() > 1
    {
        return Err(invalid().into());
    }
    if !suffix.is_empty() {
        if !key.contains('#') {
            return Err(invalid().into());
        }
        if let Some(raw) = suffix.strip_prefix(':') {
            if raw.is_empty() {
                return Err(invalid().into());
            }
        } else {
            let params = suffix
                .strip_prefix('(')
                .and_then(|s| s.strip_suffix(')'))
                .ok_or_else(invalid)?;
            if params.contains(['(', ')', '#'])
                || (!params.is_empty() && params.split(',').any(|s| s.trim().is_empty()))
            {
                return Err(invalid().into());
            }
        }
    }
    Ok(key)
}

fn shell_arg(value: &str) -> String {
    if value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || ".:_-".contains(c))
    {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

fn ambiguous(
    key: &str,
    rows: &[SearchResult],
    options: &ShowOptions<'_>,
    manifest: &ClasspathManifest,
) -> anyhow::Error {
    let mut error = CliError::general(
        "AMBIGUOUS_SYMBOL",
        format!(
            "Ambiguous reference '{}': {} symbols match.",
            options.fqn,
            rows.len()
        ),
    );
    if rows
        .iter()
        .all(|r| r.jar == rows[0].jar && r.symbol_kind == SymbolKind::Method)
    {
        error
            .message
            .push_str(" These may be overloads. Specify parameter types or a JVM descriptor.");
    }
    for row in rows {
        let duplicates = rows
            .iter()
            .filter(|other| other.jar != row.jar && other.descriptor == row.descriptor)
            .collect::<Vec<_>>();
        let mut cp = options.classpath;
        if !duplicates.is_empty() {
            cp = manifest.classpaths.iter().find_map(|(name, ids)| {
                if options.classpath.is_some_and(|requested| requested != name) {
                    return None;
                }
                let contains = |jar: &str| {
                    ids.iter()
                        .any(|&id| manifest.artifacts[id].jar_path == Path::new(jar))
                };
                (contains(&row.jar) && !duplicates.iter().any(|other| contains(&other.jar)))
                    .then_some(name.as_str())
            });
            if cp.is_none() {
                error.message.push_str(&format!(
                    "\n  Cannot isolate {} in {}. Check the classpath for duplicate JARs.",
                    row.fqn, row.jar
                ));
                continue;
            }
        }
        let reference = if row.symbol_kind == SymbolKind::Field
            || rows
                .iter()
                .any(|other| other.fqn == row.fqn && other.descriptor != row.descriptor)
        {
            format!("{key}:{}", row.descriptor)
        } else {
            row.fqn.clone()
        };
        let mut command = format!(
            "classpath-surfer show {} {}",
            shell_arg(options.gav),
            shell_arg(&reference)
        );
        if let Some(cp) = cp {
            command.push_str(&format!(" --classpath {}", shell_arg(cp)));
        }
        if let Some((start, end)) = options.lines {
            command.push_str(&format!(" --lines {start}:{end}"));
        }
        error.suggested_commands.push(command);
    }
    error.into()
}

/// Select exactly one symbol and return its source view.
pub fn run(project_dir: &Path, options: &ShowOptions<'_>) -> Result<ShowOutput> {
    let key = reference_key(options.fqn)?;
    if options.gav.contains(['*', '?']) {
        return Err(CliError::usage("INVALID_GAV","show requires an exact GAV. Use `classpath-surfer find --dependency 'group:artifact:*'` to select a version.").into());
    }
    let manifest = super::require_manifest(project_dir)?;
    let jars = super::selected_jars(&manifest, options.classpath)?;
    let reader = IndexReader::open(&project_dir.join(".classpath-surfer/index"))?;
    let query = SearchQuery {
        limit: usize::MAX,
        dependency: Some(options.gav),
        jars: Some(&jars),
        ..SearchQuery::simple(key)
    };
    let (mut candidates, _) = reader.search(&query)?;
    let suffix = &options.fqn[key.len()..];
    if let Some(raw) = suffix.strip_prefix(':') {
        candidates.retain(|row| row.descriptor == raw);
    } else if !suffix.is_empty() {
        let params = suffix[1..suffix.len() - 1]
            .split(',')
            .map(str::trim)
            .collect::<Vec<_>>();
        let canonical = format!("{key}({})", params.join(","));
        candidates.retain(|row| row.fqn == canonical);
    }
    let selected = match candidates.as_slice() {
        [] => {
            let pattern = if key.contains('.') {
                key.to_owned()
            } else {
                format!("*.{key}")
            };
            let mut command = format!("classpath-surfer find {} --access all", shell_arg(&pattern));
            if let Some(cp) = options.classpath {
                command.push_str(&format!(" --classpath {}", shell_arg(cp)));
            }
            return Err(CliError::resource_not_found(
                "SYMBOL_NOT_FOUND",
                format!("Symbol '{}' was not found with the requested filters. Use `{command}` to check available references.", options.fqn),
            ).with_suggested_command(command).into());
        }
        [only] => only,
        _ => return Err(ambiguous(key, &candidates, options, &manifest)),
    };
    let artifact = manifest.artifact_by_jar(&selected.jar).ok_or_else(|| {
        CliError::general(
            "MANIFEST_INDEX_MISMATCH",
            format!(
                "Indexed JAR '{}' is absent from manifest.json. Run `classpath-surfer sync --rebuild`.",
                selected.jar
            ),
        ).with_suggested_command("classpath-surfer sync --rebuild")
    })?;
    let class_fqn = key.split_once('#').map_or(key, |(class, _)| class);
    let member =
        (selected.symbol_kind != SymbolKind::Class).then_some(selected.simple_name.as_str());
    let resolved = resolver::resolve_source(
        class_fqn,
        project_dir,
        artifact,
        &selected.source_path,
        options.decompiler,
        options.decompiler_jar,
        options.no_decompile,
    )?;
    let mut primary = source_code_to_view(resolved);
    focus_source(
        &mut primary,
        options.lines,
        member.is_some(),
        |content| match member {
            Some(name) => resolve_member_line(
                artifact,
                class_fqn,
                name,
                selected.symbol_kind,
                &selected.descriptor,
            ),
            None => class_declaration_line(content, class_fqn),
        },
    )?;

    Ok(ShowOutput {
        fqn: selected.fqn.clone(),
        gav: selected.gav.clone(),
        classpath: options.classpath.map(str::to_owned),
        view: primary,
    })
}

fn resolve_member_line(
    artifact: &ArtifactInfo,
    class_fqn: &str,
    simple_name: &str,
    kind: SymbolKind,
    descriptor: &str,
) -> Option<usize> {
    let bytes =
        jar::extract_entry(&artifact.jar_path, &resolver::fqn_to_class_path(class_fqn)).ok()?;
    match kind {
        SymbolKind::Method => {
            let class_simple = class_fqn.rsplit(['.', '$']).next().unwrap();
            let classfile_name = if simple_name == class_simple {
                "<init>"
            } else {
                simple_name
            };
            locator::find_method_line_from_classfile(&bytes, classfile_name, Some(descriptor))
        }
        SymbolKind::Field => {
            let mut chars = simple_name.chars();
            let getter = chars
                .next()
                .map(|first| format!("get{}{}", first.to_uppercase(), chars.as_str()));
            getter
                .as_deref()
                .and_then(|name| locator::find_method_line_from_classfile(&bytes, name, None))
                .or_else(|| locator::find_method_line_from_classfile(&bytes, simple_name, None))
        }
        SymbolKind::Class => None,
    }
}

fn class_declaration_line(content: &str, class_fqn: &str) -> Option<usize> {
    let class_name = class_fqn.rsplit(['.', '$']).next().unwrap_or(class_fqn);
    let pattern = format!(
        r"(?:class|interface|enum|record|object|trait|@interface)\s+{}\b",
        regex::escape(class_name)
    );
    let declaration = regex::Regex::new(&pattern).ok()?;
    content
        .lines()
        .position(|line| declaration.is_match(line))
        .map(|index| index + 1)
}

/// Classfile line numbers refer only to original sources. Keep the entire
/// file when no usable position is available, including decompiler output.
fn focus_source(
    view: &mut SourceView,
    range: Option<(usize, usize)>,
    member: bool,
    locate: impl FnOnce(&str) -> Option<usize>,
) -> Result<()> {
    let total_lines = view.line_count;
    let symbol_line = view
        .source
        .has_source()
        .then(|| locate(&view.content))
        .flatten()
        .filter(|line| (1..=total_lines).contains(line));
    let (start, end) = match (range, symbol_line) {
        (Some((start, end)), _) => {
            if start == 0 || end < start || start > total_lines {
                return Err(CliError::usage(
                    "INVALID_LINE_RANGE",
                    format!("Range {start}:{end} is invalid for a {total_lines}-line file."),
                )
                .into());
            }
            (start, end.min(total_lines))
        }
        (None, Some(line)) if member => {
            (line.saturating_sub(25).max(1), (line + 25).min(total_lines))
        }
        (None, Some(line)) => (line, (line + 199).min(total_lines)),
        (None, None) => return Ok(()),
    };
    view.line_count = end - start + 1;
    view.content = view
        .content
        .lines()
        .skip(start - 1)
        .take(view.line_count)
        .collect::<Vec<_>>()
        .join("\n");
    view.focus = Some(FocusInfo {
        symbol_line,
        start_line: start,
        end_line: end,
        total_lines,
    });
    Ok(())
}

fn source_code_to_view(source: SourceProvider) -> SourceView {
    match source {
        SourceProvider::SourceJar {
            content,
            path,
            language,
        } => SourceView {
            line_count: content.lines().count(),
            content,
            language: language.to_string(),
            source: SourceOrigin::SourceJar {
                source_path: Some(path),
                source_language: None,
                source_file_name: None,
            },
            focus: None,
        },
        SourceProvider::Decompiler { content } => SourceView {
            line_count: content.lines().count(),
            content,
            language: "java".to_string(),
            source: SourceOrigin::Decompiled {
                source_language: None,
                source_file_name: None,
            },
            focus: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decompiled_class_and_member_keep_the_entire_file() {
        let content = "class Example {}\n".repeat(300);
        for member in [false, true] {
            let mut view = source_code_to_view(SourceProvider::Decompiler {
                content: content.clone(),
            });
            focus_source(&mut view, None, member, |_| {
                panic!("must skip classfile line lookup")
            })
            .unwrap();
            assert_eq!(view.content, content);
            assert_eq!(view.line_count, 300);
            assert!(view.focus.is_none());
            let json = serde_json::to_value(view).unwrap();
            assert_eq!(json["source"], "decompiled");
            assert!(json.get("focus").is_none());
        }
    }

    #[test]
    fn explicit_ranges_slice_decompiled_code_without_assuming_original_positions() {
        let mut view = source_code_to_view(SourceProvider::Decompiler {
            content: "one\ntwo\nthree".into(),
        });
        focus_source(&mut view, Some((2, 9)), true, |_| unreachable!()).unwrap();
        assert_eq!(view.content, "two\nthree");
        assert!(view.focus.unwrap().symbol_line.is_none());
    }
}
