//! Unambiguous symbol selection and bounded source display.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;

use crate::error::CliError;
use crate::index::reader::IndexReader;
use crate::manifest::ArtifactInfo;
use crate::model::{
    FocusInfo, SearchQuery, SearchResult, ShowOutput, SourceOrigin, SourceProvider, SourceView,
    SymbolKind,
};
use crate::parser::jar;
use crate::source::decompiler::Decompiler;
use crate::source::{locator, resolver};

/// Options for `show`.
pub struct ShowOptions<'a> {
    /// Class, method, or field FQN.
    pub fqn: &'a str,
    /// Exact Gradle classpath filter.
    pub classpath: Option<&'a str>,
    /// GAV glob filter.
    pub dependency: Option<&'a str>,
    /// Configured decompiler.
    pub decompiler: Decompiler,
    /// Optional decompiler JAR from config.
    pub decompiler_jar: Option<&'a Path>,
    /// Disable decompilation from config.
    pub no_decompile: bool,
    /// Optional inclusive 1-based source range.
    pub lines: Option<(usize, usize)>,
}

/// Select exactly one artifact and return a bounded source view.
pub fn run(project_dir: &Path, options: &ShowOptions<'_>) -> Result<ShowOutput> {
    let manifest = super::require_manifest(project_dir)?;
    let jars = super::selected_jars(&manifest, options.classpath)?;
    let reader = IndexReader::open(&project_dir.join(".classpath-surfer/index"))?;
    let query = SearchQuery {
        query: Some(options.fqn),
        symbol_types: &[],
        limit: usize::MAX,
        offset: 0,
        dependency: options.dependency,
        access_levels: &[],
        jars: Some(&jars),
        package: None,
    };
    let (results, _, _) = reader.search(&query)?;
    let mut candidates: BTreeMap<String, SearchResult> = BTreeMap::new();
    for result in results
        .into_iter()
        .filter(|result| result.fqn == options.fqn)
    {
        candidates.entry(result.jar.clone()).or_insert(result);
    }

    if candidates.is_empty() {
        return Err(CliError::resource_not_found(
            "SYMBOL_NOT_FOUND",
            format!(
                "Symbol '{}' was not found with the requested filters.",
                options.fqn
            ),
        )
        .into());
    }
    if candidates.len() > 1 {
        let commands = candidates
            .values()
            .map(|candidate| {
                let mut command = format!(
                    "  classpath-surfer show {} --dependency {}",
                    options.fqn, candidate.gav
                );
                if let Some(classpath) = options.classpath {
                    command.push_str(&format!(" --classpath {classpath}"));
                }
                command
            })
            .collect::<Vec<_>>()
            .join("\n");
        return Err(CliError::general(
            "AMBIGUOUS_SYMBOL",
            format!(
                "{} dependencies contain {}\n{commands}",
                candidates.len(),
                options.fqn
            ),
        )
        .into());
    }

    let selected = candidates.into_values().next().unwrap();
    let artifact = manifest.artifact_by_jar(&selected.jar).ok_or_else(|| {
        CliError::general(
            "MANIFEST_INDEX_MISMATCH",
            format!(
                "Indexed JAR '{}' is absent from manifest.json. Run `classpath-surfer sync --rebuild`.",
                selected.jar
            ),
        ).with_suggested_command("classpath-surfer sync --rebuild")
    })?;
    let (class_fqn, member) = match selected.symbol_kind {
        SymbolKind::Class => (options.fqn.to_string(), None),
        kind => {
            let suffix = format!(".{}", selected.simple_name);
            let class_fqn = options
                .fqn
                .strip_suffix(&suffix)
                .unwrap_or(options.fqn)
                .to_string();
            (class_fqn, Some((selected.simple_name.clone(), kind)))
        }
    };
    let resolved = resolver::resolve_source(
        &class_fqn,
        project_dir,
        artifact,
        options.decompiler,
        options.decompiler_jar,
        options.no_decompile,
    )?;
    let mut primary = source_code_to_view(&resolved.primary);
    let declaration_line = class_declaration_line(&primary.content, &class_fqn).unwrap_or(1);
    let symbol_line = match &member {
        Some((name, kind)) => {
            resolve_member_line(artifact, &class_fqn, name, *kind).unwrap_or(declaration_line)
        }
        None => declaration_line,
    };
    let range = options.lines.unwrap_or_else(|| match member {
        Some(_) => (
            symbol_line.saturating_sub(25).max(1),
            symbol_line.saturating_add(25),
        ),
        None => (declaration_line, declaration_line.saturating_add(199)),
    });
    apply_window(&mut primary, range, symbol_line)?;

    Ok(ShowOutput {
        fqn: options.fqn.to_string(),
        gav: resolved.gav,
        jar: selected.jar,
        symbol_name: member.map(|(name, _)| name),
        primary,
        secondary: resolved.secondary.as_ref().map(source_code_to_view),
    })
}

fn resolve_member_line(
    artifact: &ArtifactInfo,
    class_fqn: &str,
    simple_name: &str,
    kind: SymbolKind,
) -> Option<usize> {
    let bytes =
        jar::extract_entry(&artifact.jar_path, &resolver::fqn_to_class_path(class_fqn)).ok()?;
    match kind {
        SymbolKind::Method => {
            let class_simple = class_fqn
                .rsplit('.')
                .next()
                .unwrap_or(class_fqn)
                .replace('$', ".");
            let classfile_name = if simple_name == class_simple {
                "<init>"
            } else {
                simple_name
            };
            locator::find_method_line_from_classfile(&bytes, classfile_name)
        }
        SymbolKind::Field => {
            let mut chars = simple_name.chars();
            let getter = chars
                .next()
                .map(|first| format!("get{}{}", first.to_uppercase(), chars.as_str()));
            getter
                .as_deref()
                .and_then(|name| locator::find_method_line_from_classfile(&bytes, name))
                .or_else(|| locator::find_method_line_from_classfile(&bytes, simple_name))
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

fn apply_window(view: &mut SourceView, range: (usize, usize), symbol_line: usize) -> Result<()> {
    let lines: Vec<&str> = view.content.lines().collect();
    let total_lines = lines.len();
    let (start, requested_end) = range;
    if start == 0 || requested_end < start || start > total_lines.max(1) {
        return Err(CliError::usage(
            "INVALID_LINE_RANGE",
            format!(
                "Line range {start}:{requested_end} is invalid for a {total_lines}-line source file"
            ),
        )
        .into());
    }
    let end = requested_end.min(total_lines);
    view.content = if total_lines == 0 {
        String::new()
    } else {
        lines[start - 1..end].join("\n")
    };
    view.line_count = end.saturating_sub(start) + usize::from(total_lines > 0);
    view.focus = Some(FocusInfo {
        symbol_line,
        start_line: start,
        end_line: end,
        total_lines,
    });
    if let SourceOrigin::SourceJar {
        source_path: Some(path),
        ..
    } = &mut view.source
    {
        *path = format!("{path}#L{start}-L{end}");
    }
    Ok(())
}

fn source_code_to_view(source: &SourceProvider) -> SourceView {
    match source {
        SourceProvider::SourceJar {
            content,
            path,
            language,
        } => SourceView {
            line_count: content.lines().count(),
            content: content.clone(),
            language: language.to_string(),
            source: SourceOrigin::SourceJar {
                source_path: Some(path.clone()),
                source_language: Some(*language),
                source_file_name: None,
            },
            focus: None,
        },
        SourceProvider::Decompiler { content } => SourceView {
            line_count: content.lines().count(),
            content: content.clone(),
            language: "java".to_string(),
            source: SourceOrigin::Decompiled {
                source_language: None,
                source_file_name: None,
            },
            focus: None,
        },
    }
}
