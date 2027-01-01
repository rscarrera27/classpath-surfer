use std::collections::BTreeMap;
use std::path::PathBuf;

use classpath_surfer::cli;
use classpath_surfer::error::CliError;
use classpath_surfer::manifest::{ArtifactInfo, ClasspathManifest, ResolutionFailure};
use classpath_surfer::model::{GlobShape, SearchQuery, classify_glob, reverse_str};

fn artifact(gav: &str, jar: &str) -> ArtifactInfo {
    ArtifactInfo {
        gav: gav.to_string(),
        jar_path: PathBuf::from(jar),
        source_jar_path: None,
        size: Some(10),
        modified: Some(20),
        local: false,
    }
}

fn manifest(artifacts: Vec<ArtifactInfo>) -> ClasspathManifest {
    ClasspathManifest {
        gradle_version: String::new(),
        extraction_timestamp: String::new(),
        artifacts,
        classpaths: BTreeMap::new(),
        failures: Vec::new(),
    }
}

#[test]
fn manifest_diff_uses_jar_identity_and_detects_local_changes() {
    let previous = manifest(vec![artifact("example:lib:1", "/a.jar")]);
    let mut current = manifest(vec![
        artifact("example:lib:1", "/a.jar"),
        artifact("example:lib:1", "/a-tests.jar"),
    ]);
    current
        .classpaths
        .insert(":app:runtimeClasspath".into(), vec![0, 1]);
    let diff = classpath_surfer::manifest::diff::compute_diff(&current, &previous);
    assert!(diff.added.contains("/a-tests.jar"));
    assert!(diff.unchanged.contains("/a.jar"));

    // Moving a JAR between configurations does not rewrite its symbols.
    let without_classpath = manifest(vec![
        artifact("example:lib:1", "/a.jar"),
        artifact("example:lib:1", "/a-tests.jar"),
    ]);
    assert_eq!(
        classpath_surfer::manifest::diff::compute_diff(&without_classpath, &current),
        classpath_surfer::manifest::diff::ManifestDiff {
            added: Default::default(),
            removed: Default::default(),
            changed: Default::default(),
            unchanged: ["/a.jar".into(), "/a-tests.jar".into()]
                .into_iter()
                .collect(),
        }
    );

    current.artifacts[0].local = true;
    current.artifacts[0].size = Some(11);
    let diff = classpath_surfer::manifest::diff::compute_diff(&current, &without_classpath);
    assert!(diff.changed.contains("/a.jar"));
}

#[test]
fn manifest_selects_exact_classpath_and_fails_closed() {
    let mut index = manifest(vec![
        artifact("a:b:1", "/a.jar"),
        artifact("c:d:2", "/b.jar"),
    ]);
    index
        .classpaths
        .insert(":app:compileClasspath".into(), vec![1]);
    index.failures.push(ResolutionFailure {
        classpath: ":app:runtimeClasspath".into(),
        cause: "missing module".into(),
    });
    assert_eq!(
        index
            .select_artifacts(Some(":app:compileClasspath"))
            .unwrap(),
        [1]
    );

    let unknown = index
        .select_artifacts(Some(":app:testClasspath"))
        .unwrap_err();
    let unknown = unknown.downcast_ref::<CliError>().unwrap();
    assert_eq!(unknown.error_code, "UNKNOWN_CLASSPATH");
    assert!(unknown.message.contains(":app:compileClasspath"));
    assert!(unknown.message.contains(":app:runtimeClasspath"));

    for classpath in [Some(":app:runtimeClasspath"), None] {
        let error = index.select_artifacts(classpath).unwrap_err();
        assert_eq!(
            error.downcast_ref::<CliError>().unwrap().error_code,
            "CLASSPATH_RESOLUTION_FAILED"
        );
    }
}

#[test]
fn merge_preserves_same_gav_jars_and_classpath_order() {
    let temp = tempfile::tempdir().unwrap();
    let export = temp.path().join("classpath-surfer");
    std::fs::create_dir(&export).unwrap();
    std::fs::write(
        export.join("app.json"),
        r#"{
          "module_path": ":app",
          "artifacts": [
            {"gav":"example:lib:1","jar":"/main.jar","sourceJar":"/main-sources.jar","local":false},
            {"gav":"example:lib:1","jar":"/tests.jar","local":false}
          ],
          "classpaths": {":app:runtimeClasspath":[1,0]},
          "failures": []
        }"#,
    )
    .unwrap();
    let merged = classpath_surfer::manifest::merge::merge_module_manifests(temp.path()).unwrap();
    assert_eq!(merged.artifacts.len(), 2);
    assert_eq!(merged.classpaths[":app:runtimeClasspath"].len(), 2);
    let ordered: Vec<_> = merged.classpaths[":app:runtimeClasspath"]
        .iter()
        .map(|index| merged.artifacts[*index].jar_key())
        .collect();
    assert_eq!(ordered, ["/tests.jar", "/main.jar"]);
    assert!(merged.artifacts.iter().any(|artifact| {
        artifact.jar_key() == "/main.jar"
            && artifact.source_jar_path == Some(PathBuf::from("/main-sources.jar"))
    }));
}

#[test]
fn install_is_idempotent() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("project");
    std::fs::create_dir(&project).unwrap();
    cli::sync::install(&project).unwrap();
    let first = std::fs::read_to_string(project.join(".classpath-surfer/config.json")).unwrap();
    for legacy in ["classpath-manifest.json", "indexed-manifest.json"] {
        std::fs::write(project.join(".classpath-surfer").join(legacy), "{}").unwrap();
    }
    cli::sync::install(&project).unwrap();
    for legacy in ["classpath-manifest.json", "indexed-manifest.json"] {
        assert!(!project.join(".classpath-surfer").join(legacy).exists());
    }
    assert_eq!(
        first,
        std::fs::read_to_string(project.join(".classpath-surfer/config.json")).unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(project.join(".gitignore"))
            .unwrap()
            .lines()
            .filter(|line| *line == ".classpath-surfer/")
            .count(),
        1
    );
}

#[test]
fn convention_script_addition_marks_index_stale() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("project");
    let included = project.join("build-logic");
    let scripts = included.join("src/main/groovy");
    std::fs::create_dir_all(&scripts).unwrap();
    std::fs::create_dir_all(project.join(".classpath-surfer")).unwrap();
    let export = temp.path().join("export");
    std::fs::create_dir(&export).unwrap();
    std::fs::write(
        export.join("projects.json"),
        serde_json::to_string(&vec![included]).unwrap(),
    )
    .unwrap();
    classpath_surfer::staleness::writer::update_markers(&project, &export).unwrap();
    assert!(!classpath_surfer::staleness::buildfiles::check_build_files(&project).unwrap());
    std::fs::write(
        scripts.join("java-conventions.gradle"),
        "plugins { id 'java' }",
    )
    .unwrap();
    assert!(classpath_surfer::staleness::buildfiles::check_build_files(&project).unwrap());
}

#[test]
fn local_jar_hints_are_opt_in_even_for_indexed_artifacts() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("project");
    let surfer = project.join(".classpath-surfer");
    std::fs::create_dir_all(surfer.join("index")).unwrap();
    let jar = project.join("local.jar");
    std::fs::write(&jar, b"a").unwrap();
    let metadata = std::fs::metadata(&jar).unwrap();
    let modified = metadata
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let mut local = artifact("local:local.jar", jar.to_str().unwrap());
    local.local = true;
    local.size = Some(metadata.len());
    local.modified = Some(modified);
    std::fs::write(
        surfer.join("manifest.json"),
        serde_json::to_string(&manifest(vec![local])).unwrap(),
    )
    .unwrap();
    std::fs::write(surfer.join("index/meta.json"), "{}").unwrap();
    std::fs::write(
        surfer.join("index/version"),
        classpath_surfer::index::compat::INDEX_VERSION.to_string(),
    )
    .unwrap();
    let export = temp.path().join("export");
    std::fs::create_dir(&export).unwrap();
    classpath_surfer::staleness::writer::update_markers(&project, &export).unwrap();
    assert!(!classpath_surfer::staleness::is_stale(&project).unwrap());
    std::fs::write(&jar, b"ignored by default").unwrap();
    assert!(!classpath_surfer::staleness::is_stale(&project).unwrap());
    let config = classpath_surfer::config::Config {
        sync_hint_paths: vec!["**/*.jar".into()],
        ..Default::default()
    };
    config.save(&project).unwrap();
    classpath_surfer::staleness::writer::update_markers(&project, &export).unwrap();
    assert!(!classpath_surfer::staleness::is_stale(&project).unwrap());
    std::fs::write(&jar, b"changed size").unwrap();
    assert!(classpath_surfer::staleness::is_stale(&project).unwrap());
}

#[test]
fn export_configuration_changes_mark_index_stale_selectively() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("project");
    std::fs::create_dir(&project).unwrap();
    cli::sync::install(&project).unwrap();
    let surfer = project.join(".classpath-surfer");
    std::fs::create_dir_all(surfer.join("index")).unwrap();
    std::fs::write(surfer.join("index/meta.json"), "{}").unwrap();
    std::fs::write(
        surfer.join("index/version"),
        classpath_surfer::index::compat::INDEX_VERSION.to_string(),
    )
    .unwrap();
    std::fs::write(
        surfer.join("manifest.json"),
        serde_json::to_string(&ClasspathManifest::empty()).unwrap(),
    )
    .unwrap();
    let export = temp.path().join("export");
    std::fs::create_dir(&export).unwrap();
    classpath_surfer::staleness::writer::update_markers(&project, &export).unwrap();
    assert!(!classpath_surfer::staleness::is_stale(&project).unwrap());

    // Lookup/decompiler-only settings do not force a Gradle re-export.
    let mut config = classpath_surfer::config::Config::load(&project).unwrap();
    config.decompiler = classpath_surfer::source::decompiler::Decompiler::Vineflower;
    config.no_decompile = true;
    config.gradle_timeout = Some(1);
    config.save(&project).unwrap();
    assert!(!classpath_surfer::staleness::is_stale(&project).unwrap());

    config.configurations.push("testCompileClasspath".into());
    config.save(&project).unwrap();
    assert!(classpath_surfer::staleness::is_stale(&project).unwrap());
    classpath_surfer::staleness::writer::update_markers(&project, &export).unwrap();
    assert!(!classpath_surfer::staleness::is_stale(&project).unwrap());

    // Properties and wrapper changes can also alter the resolved artifact set.
    std::fs::write(project.join("gradle.properties"), "example=true").unwrap();
    assert!(classpath_surfer::staleness::is_stale(&project).unwrap());
    assert!(
        classpath_surfer::config::DEFAULT_SYNC_HINT_PATHS
            .contains(&"**/gradle/wrapper/gradle-wrapper.properties")
    );
}

#[test]
fn glob_helpers_cover_prefix_suffix_and_wildcards() {
    assert_eq!(classify_glob("Foo*"), GlobShape::Prefix);
    assert_eq!(classify_glob("*List"), GlobShape::Suffix);
    assert_eq!(classify_glob("*Foo*"), GlobShape::Mixed);
    assert!(classpath_surfer::model::matches_glob_pattern(
        "com.google.guava:guava:33.0-jre",
        "com.google.*:guava:*"
    ));
    assert!(classpath_surfer::model::matches_glob_pattern(
        "io.netty:netty-all:4.1",
        "*:netty-?ll:*"
    ));
    assert_eq!(reverse_str("ImmutableList"), "tsiLelbatummI");
}

#[test]
fn find_without_index_suggests_sync() {
    let temp = tempfile::tempdir().unwrap();
    let error = cli::find::run(temp.path(), &SearchQuery::simple("Foo"), None).unwrap_err();
    let error = error.downcast_ref::<CliError>().unwrap();
    assert_eq!(error.exit_code, 3);
    assert_eq!(error.error_code, "INDEX_NOT_FOUND");
    assert_eq!(
        error.suggested_command.as_deref(),
        Some("classpath-surfer sync")
    );
}

#[test]
fn search_result_serializes_jar_without_symbol_classpaths() {
    use classpath_surfer::model::{SearchResult, SignatureDisplay, SymbolKind};
    let result = SearchResult {
        gav: "example:lib:1".into(),
        jar: "/lib.jar".into(),
        symbol_kind: SymbolKind::Class,
        fqn: "example.Library".into(),
        simple_name: "Library".into(),
        signature: SignatureDisplay {
            java: "public class Library".into(),
            kotlin: None,
        },
        access_flags: "public".into(),
        source: "source_jar".into(),
        source_language: None,
    };
    let json = serde_json::to_value(result).unwrap();
    assert_eq!(json["jar"], "/lib.jar");
    assert!(json.get("classpaths").is_none());
}

#[test]
fn jar_filter_precedes_pagination_and_stable_tie_breaking() {
    use classpath_surfer::index::{reader::IndexReader, schema::build_schema};
    let dir = tempfile::tempdir().unwrap();
    let schema = build_schema();
    let index = tantivy::Index::create_in_dir(dir.path(), schema.clone()).unwrap();
    let mut writer = index
        .writer::<tantivy::TantivyDocument>(20_000_000)
        .unwrap();
    for (gav, jar) in [("z:lib:1", "/z.jar"), ("a:lib:1", "/a.jar")] {
        writer
            .add_document(tantivy::doc!(
                schema.get_field("gav").unwrap() => gav,
                schema.get_field("jar").unwrap() => jar,
                schema.get_field("fqn").unwrap() => "example.foo.Bar",
                schema.get_field("symbol_kind").unwrap() => "class"
            ))
            .unwrap();
    }
    writer.commit().unwrap();
    let reader = IndexReader::open(dir.path()).unwrap();
    let jars = vec!["/a.jar".to_string()];
    let mut query = SearchQuery::with_types("example.foo.Bar", &[]);
    query.jars = Some(&jars);
    query.limit = 1;
    assert_eq!(reader.search(&query).unwrap().1, 1);
    query.limit = 0;
    let (rows, total, _) = reader.search(&query).unwrap();
    assert_eq!((rows.len(), total), (0, 1));

    query.jars = None;
    query.limit = 20;
    let (rows, total, _) = reader.search(&query).unwrap();
    assert_eq!(total, 2);
    assert_eq!(rows[0].gav, "a:lib:1");
    assert_eq!(rows[1].gav, "z:lib:1");
}

#[test]
fn deleted_jar_is_absent_from_term_lists() {
    use classpath_surfer::index::{reader::IndexReader, schema::build_schema};
    let dir = tempfile::tempdir().unwrap();
    let schema = build_schema();
    let index = tantivy::Index::create_in_dir(dir.path(), schema.clone()).unwrap();
    let gav = schema.get_field("gav").unwrap();
    let package = schema.get_field("package").unwrap();
    let mut writer = index
        .writer::<tantivy::TantivyDocument>(20_000_000)
        .unwrap();
    for name in ["removed", "kept"] {
        writer
            .add_document(tantivy::doc!(gav => name, package => name))
            .unwrap();
    }
    writer.commit().unwrap();
    writer.delete_term(tantivy::Term::from_field_text(gav, "removed"));
    writer.commit().unwrap();
    let reader = IndexReader::open(dir.path()).unwrap();
    let expected = vec![("kept".to_string(), 1)];
    assert_eq!(reader.list_gavs().unwrap(), expected);
    assert_eq!(reader.list_packages().unwrap(), expected);
}

#[test]
fn manifest_rejects_old_module_layout() {
    let temp = tempfile::tempdir().unwrap();
    let surfer = temp.path().join(".classpath-surfer");
    std::fs::create_dir(&surfer).unwrap();
    std::fs::write(surfer.join("manifest.json"), r#"{"modules":[]}"#).unwrap();
    assert!(ClasspathManifest::load(temp.path()).is_err());
}

#[test]
fn missing_decompiler_suggests_config_and_backend_environment_variable() {
    use classpath_surfer::source::decompiler::{Decompiler, decompile};
    let temp = tempfile::tempdir().unwrap();
    for backend in [Decompiler::Cfr, Decompiler::Vineflower] {
        let error = decompile(&[], backend, Some(&temp.path().join("missing.jar"))).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("decompiler_jar"));
        assert!(message.contains(backend.env_var()));
        assert!(!message.contains("--decompiler-jar"));
    }
}

#[test]
fn sync_hint_paths_replace_defaults_and_detect_file_set_changes() {
    use classpath_surfer::config::{Config, DEFAULT_SYNC_HINT_PATHS};
    use classpath_surfer::staleness::{buildfiles::check_build_files, writer::update_markers};
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("project");
    let export = temp.path().join("export");
    std::fs::create_dir_all(project.join("versions/nested")).unwrap();
    std::fs::create_dir(&export).unwrap();
    cli::sync::install(&project).unwrap();
    let file = project.join(".classpath-surfer/config.json");
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(
        json["sync_hint_paths"],
        serde_json::json!(DEFAULT_SYNC_HINT_PATHS)
    );
    std::fs::write(&file, "{}").unwrap();
    let mut config = Config::load(&project).unwrap();
    assert_eq!(config.sync_hint_paths, DEFAULT_SYNC_HINT_PATHS);
    let save = || update_markers(&project, &export).unwrap();
    let changed = || check_build_files(&project).unwrap();
    save();
    assert!(!changed());
    config.sync_hint_paths = vec!["versions/**/*.txt".into(), "../shared.properties".into()];
    config.save(&project).unwrap();
    assert!(changed());
    save();
    std::fs::write(project.join("gradle.lockfile"), "ignored").unwrap();
    std::fs::write(project.join("build.gradle"), "ignored").unwrap();
    assert!(!changed());
    for path in [
        project.join("versions/nested/lib.txt"),
        temp.path().join("shared.properties"),
    ] {
        std::fs::write(&path, "v1").unwrap();
        assert!(changed(), "{}", path.display());
        save();
        assert!(!changed());
        std::fs::write(&path, "v2.0").unwrap();
        assert!(changed());
        save();
        std::fs::remove_file(&path).unwrap();
        assert!(changed());
        save();
    }
    config.sync_hint_paths.clear();
    config.save(&project).unwrap();
    assert!(changed());
    save();
    std::fs::write(project.join("versions/version.txt"), "v3").unwrap();
    assert!(!changed());
}

#[test]
fn default_hints_track_external_builds_and_ignore_generated_files() {
    use classpath_surfer::staleness::{buildfiles::check_build_files, writer::update_markers};
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("project");
    let external = temp.path().join("other");
    let export = temp.path().join("export");
    for dir in [&project, &external, &export] {
        std::fs::create_dir(dir).unwrap();
    }
    cli::sync::install(&project).unwrap();
    std::fs::write(
        export.join("projects.json"),
        serde_json::to_vec(&[&external]).unwrap(),
    )
    .unwrap();
    update_markers(&project, &export).unwrap();
    for dir in ["build", ".gradle", ".classpath-surfer"] {
        std::fs::create_dir_all(project.join(dir)).unwrap();
        std::fs::write(project.join(dir).join("generated.gradle"), "").unwrap();
    }
    assert!(!check_build_files(&project).unwrap());
    std::fs::write(external.join("build.gradle.kts"), "").unwrap();
    assert!(check_build_files(&project).unwrap());
    update_markers(&project, &export).unwrap();
    std::fs::create_dir_all(project.join("app/gradle")).unwrap();
    std::fs::write(project.join("app/gradle/custom.toml"), "").unwrap();
    assert!(!check_build_files(&project).unwrap());
    std::fs::write(project.join("app/gradle/libs.versions.toml"), "").unwrap();
    assert!(check_build_files(&project).unwrap());
}
