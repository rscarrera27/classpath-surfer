mod common;

use std::collections::BTreeSet;

use classpath_surfer::cli;
use classpath_surfer::error::CliError;
use classpath_surfer::index::reader::IndexReader;
use classpath_surfer::model::{AccessLevel, SearchQuery, SymbolKind};
use classpath_surfer::source::decompiler::Decompiler;
use common::require_indexed_project;

#[test]
fn kotlin_metadata_extraction() {
    let project = require_indexed_project!();
    let reader = IndexReader::open(&project.index_dir()).unwrap();
    let (results, _, _) = reader
        .search(&SearchQuery {
            limit: 20,
            ..SearchQuery::with_types("CoroutineScope", &[SymbolKind::Class])
        })
        .unwrap();
    let scope = results
        .iter()
        .find(|result| result.fqn == "kotlinx.coroutines.CoroutineScope")
        .unwrap();
    assert_eq!(
        scope
            .source_language
            .map(|language| language.to_string())
            .as_deref(),
        Some("kotlin")
    );
    assert!(
        scope
            .signature
            .kotlin
            .as_deref()
            .unwrap()
            .contains("interface")
    );

    for fqn in [
        "kotlinx.serialization.json.Json",
        "kotlinx.coroutines.Deferred",
        "kotlinx.coroutines.Job",
    ] {
        assert!(
            reader.search(&SearchQuery::simple(fqn)).unwrap().1 > 0,
            "{fqn}"
        );
    }
}

#[test]
fn symbols_from_all_fixture_languages_and_libraries() {
    let project = require_indexed_project!();
    let reader = IndexReader::open(&project.index_dir()).unwrap();
    for fqn in [
        "com.google.common.collect.ImmutableList",
        "org.apache.commons.lang3.StringUtils",
        "com.google.gson.Gson",
        "io.ktor.client.HttpClient",
        "kotlinx.datetime.Instant",
        "kotlinx.io.Buffer",
        "dagger.Component",
        "org.springframework.core.env.Environment",
        "okhttp3.OkHttpClient",
        "org.slf4j.Logger",
        "jakarta.servlet.http.HttpServlet",
        "scala.Option",
        "clojure.lang.RT",
    ] {
        assert!(
            reader.search(&SearchQuery::simple(fqn)).unwrap().1 > 0,
            "missing {fqn}"
        );
    }
    assert!(reader.count_symbols().unwrap() > 1000);
}

#[test]
fn smart_fqn_and_glob_search_modes() {
    let project = require_indexed_project!();
    let reader = IndexReader::open(&project.index_dir()).unwrap();
    for query in [
        "immutable list",
        "Immutable*",
        "*List",
        "com.google.common.collect.Immutable*",
    ] {
        let (results, count, _) = reader
            .search(&SearchQuery {
                limit: 100,
                ..SearchQuery::with_types(query, &[SymbolKind::Class])
            })
            .unwrap();
        assert!(count > 0, "{query}");
        assert!(
            results
                .iter()
                .any(|result| result.fqn.contains("Immutable")),
            "{query}"
        );
    }
    let (results, count, _) = reader
        .search(&SearchQuery::simple(
            "com.google.common.collect.ImmutableList",
        ))
        .unwrap();
    assert_eq!(count, 1);
    assert_eq!(results[0].fqn, "com.google.common.collect.ImmutableList");
}

#[test]
fn dependency_kind_and_access_filters_combine_with_and() {
    let project = require_indexed_project!();
    let query = SearchQuery {
        query: None,
        symbol_types: &[SymbolKind::Class],
        limit: 100,
        offset: 0,
        dependency: Some("com.google.code.gson:gson:*"),
        access_levels: &[AccessLevel::Public],
        jars: None,
        package: None,
    };
    let output = cli::find::run(&project.project_dir, &query, None).unwrap();
    assert!(!output.results.is_empty());
    assert!(output.results.iter().all(|result| {
        result.symbol_kind == SymbolKind::Class
            && result.gav.starts_with("com.google.code.gson:gson:")
            && result.access_flags.contains("public")
    }));
}

#[test]
fn empty_find_is_a_successful_empty_output() {
    let project = require_indexed_project!();
    let output = cli::find::run(
        &project.project_dir,
        &SearchQuery::simple("XyzNonExistentClassName12345"),
        None,
    )
    .unwrap();
    assert!(output.results.is_empty());
    assert_eq!(output.total_matches, 0);
    assert!(!output.has_more);
}

#[test]
fn manifest_owns_exact_classpaths_and_unique_jars() {
    let project = require_indexed_project!();
    let manifest = common::read_manifest(&project.project_dir);
    let jars: BTreeSet<_> = manifest
        .artifacts
        .iter()
        .map(|artifact| artifact.jar_key())
        .collect();
    assert_eq!(jars.len(), manifest.artifacts.len());
    assert!(manifest.failures.is_empty());
    assert!(manifest.classpaths.contains_key(":app:compileClasspath"));
    assert!(manifest.classpaths.contains_key(":app:runtimeClasspath"));
    assert!(manifest.classpaths.contains_key(":lib:compileClasspath"));
    assert!(
        manifest
            .artifacts
            .iter()
            .any(|artifact| artifact.source_jar_path.is_some())
    );
    for indices in manifest.classpaths.values() {
        assert!(
            indices
                .iter()
                .all(|index| *index < manifest.artifacts.len())
        );
    }
    assert!(
        !project
            .project_dir
            .join(".classpath-surfer/classpath-manifest.json")
            .exists()
    );
    assert!(
        !project
            .project_dir
            .join(".classpath-surfer/indexed-manifest.json")
            .exists()
    );
}

#[test]
fn classpath_filter_uses_only_manifest_jars() {
    let project = require_indexed_project!();
    let app_guava = cli::find::run(
        &project.project_dir,
        &SearchQuery::with_types(
            "com.google.common.collect.ImmutableList",
            &[SymbolKind::Class],
        ),
        Some(":app:compileClasspath"),
    )
    .unwrap();
    assert_eq!(app_guava.results.len(), 1);
    let app_commons = cli::find::run(
        &project.project_dir,
        &SearchQuery::with_types("org.apache.commons.lang3.StringUtils", &[SymbolKind::Class]),
        Some(":app:compileClasspath"),
    )
    .unwrap();
    assert!(app_commons.results.is_empty());
    let lib_commons = cli::find::run(
        &project.project_dir,
        &SearchQuery::with_types("org.apache.commons.lang3.StringUtils", &[SymbolKind::Class]),
        Some(":lib:compileClasspath"),
    )
    .unwrap();
    assert_eq!(lib_commons.results.len(), 1);
}

#[test]
fn deps_supports_substring_glob_classpath_and_limit() {
    let project = require_indexed_project!();
    let substring = cli::deps::run(&project.project_dir, Some("gson"), None, 50).unwrap();
    assert!(
        substring
            .dependencies
            .iter()
            .any(|dependency| dependency.gav.contains(":gson:"))
    );
    let glob = cli::deps::run(&project.project_dir, Some("com.google.*:*"), None, 100).unwrap();
    assert!(
        glob.dependencies
            .iter()
            .all(|dependency| dependency.gav.starts_with("com.google."))
    );
    let limited =
        cli::deps::run(&project.project_dir, None, Some(":app:runtimeClasspath"), 2).unwrap();
    assert_eq!(limited.dependencies.len(), 2);
    assert!(limited.has_more);
}

fn show_options<'a>(fqn: &'a str, lines: Option<(usize, usize)>) -> cli::show::ShowOptions<'a> {
    cli::show::ShowOptions {
        fqn,
        classpath: None,
        dependency: None,
        decompiler: Decompiler::Cfr,
        decompiler_jar: None,
        no_decompile: true,
        lines,
    }
}

#[test]
fn show_returns_bounded_class_and_member_source() {
    let project = require_indexed_project!();
    let class = cli::show::run(
        &project.project_dir,
        &show_options("com.google.gson.Gson", None),
    )
    .unwrap();
    assert!(class.primary.content.contains("class Gson"));
    assert!(class.primary.line_count <= 200);
    assert!(class.primary.source.has_source());
    let class_focus = class.primary.focus.as_ref().unwrap();
    assert!(
        class
            .primary
            .content
            .lines()
            .next()
            .unwrap()
            .contains("class Gson")
            || class_focus.start_line > 1
    );

    let method = cli::show::run(
        &project.project_dir,
        &show_options("com.google.gson.Gson.fromJson", None),
    )
    .unwrap();
    assert_eq!(method.symbol_name.as_deref(), Some("fromJson"));
    assert!(method.primary.content.contains("fromJson"));
    assert!(method.primary.line_count <= 51);
    let focus = method.primary.focus.as_ref().unwrap();
    assert!(focus.start_line <= focus.symbol_line && focus.symbol_line <= focus.end_line);
}

#[test]
fn show_lines_reads_an_explicit_source_range() {
    let project = require_indexed_project!();
    let output = cli::show::run(
        &project.project_dir,
        &show_options("com.google.gson.Gson", Some((1, 5))),
    )
    .unwrap();
    assert_eq!(output.primary.line_count, 5);
    let focus = output.primary.focus.as_ref().unwrap();
    assert_eq!((focus.start_line, focus.end_line), (1, 5));
    assert!(
        output
            .primary
            .source
            .source_path()
            .unwrap()
            .ends_with("#L1-L5")
    );
}

#[test]
fn show_not_found_is_classified() {
    let project = require_indexed_project!();
    let error = cli::show::run(
        &project.project_dir,
        &show_options("example.missing.Symbol", None),
    )
    .unwrap_err();
    let error = error.downcast_ref::<CliError>().unwrap();
    assert_eq!(error.exit_code, 3);
    assert_eq!(error.error_code, "SYMBOL_NOT_FOUND");
}

#[test]
fn source_resolver_uses_the_selected_artifact() {
    let project = require_indexed_project!();
    let manifest = common::read_manifest(&project.project_dir);
    let gson = manifest
        .artifacts
        .iter()
        .find(|artifact| artifact.gav.contains(":gson:"))
        .unwrap();
    let source = classpath_surfer::source::resolver::resolve_source(
        "com.google.gson.Gson",
        &project.project_dir,
        gson,
        Decompiler::Cfr,
        None,
        true,
    )
    .unwrap();
    assert_eq!(source.gav, gson.gav);
}

#[test]
fn locator_reads_method_line_numbers() {
    let project = require_indexed_project!();
    let manifest = common::read_manifest(&project.project_dir);
    let gson = manifest
        .artifacts
        .iter()
        .find(|artifact| artifact.gav.contains(":gson:"))
        .unwrap();
    let bytes =
        classpath_surfer::parser::jar::extract_entry(&gson.jar_path, "com/google/gson/Gson.class")
            .unwrap();
    let locator = classpath_surfer::source::locator::find_method_line_from_classfile;
    assert!(locator(&bytes, "fromJson").is_some());
    assert!(locator(&bytes, "<init>").is_some());
    assert!(locator(&bytes, "nonExistentMethod").is_none());
}

#[test]
fn repeated_find_results_have_identical_order() {
    let project = require_indexed_project!();
    let query = SearchQuery {
        query: None,
        symbol_types: &[SymbolKind::Class],
        limit: 100,
        offset: 0,
        dependency: Some("com.google.code.gson:gson:*"),
        access_levels: &[AccessLevel::Public],
        jars: None,
        package: None,
    };
    let first = cli::find::run(&project.project_dir, &query, None).unwrap();
    let second = cli::find::run(&project.project_dir, &query, None).unwrap();
    let keys = |output: &classpath_surfer::model::SearchOutput| {
        output
            .results
            .iter()
            .map(|result| (result.fqn.clone(), result.gav.clone(), result.jar.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(&first), keys(&second));
}
