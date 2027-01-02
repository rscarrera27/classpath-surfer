mod common;

use classpath_surfer::cli;
use classpath_surfer::error::CliError;
use classpath_surfer::index::reader::IndexReader;
use classpath_surfer::model::{SearchQuery, SymbolKind};
use classpath_surfer::source::decompiler::Decompiler;
use classpath_surfer::staleness;
use common::require_jdk;

#[test]
fn incremental_indexing_removes_only_changed_jars() {
    let java = require_jdk!("21");
    let (_temp, project) = common::fresh_project("8.14");
    common::refresh_with_java_home(&project, &java);
    let index_dir = project.join(".classpath-surfer/index");
    let initial = IndexReader::open(&index_dir)
        .unwrap()
        .count_symbols()
        .unwrap();

    let build = project.join("app/build.gradle");
    let content = std::fs::read_to_string(&build).unwrap();
    std::fs::write(
        &build,
        content
            .lines()
            .filter(|line| !line.contains("gson"))
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let output = cli::sync::run_with_java_home(&project, false, Some(&java)).unwrap();
    assert_eq!(output.mode, "incremental");

    let reader = IndexReader::open(&index_dir).unwrap();
    assert_eq!(
        reader
            .search(&SearchQuery::with_types("*.Gson", &[SymbolKind::Class]))
            .unwrap()
            .1,
        0
    );
    assert!(
        reader
            .search(&SearchQuery::with_types(
                "*.ImmutableList",
                &[SymbolKind::Class]
            ))
            .unwrap()
            .1
            > 0
    );
    assert!(reader.count_symbols().unwrap() < initial);
}

#[test]
fn staleness_detection_and_successful_resync() {
    let java = require_jdk!("21");
    let (_temp, project) = common::fresh_project("8.14");
    common::refresh_with_java_home(&project, &java);
    assert!(!staleness::is_stale(&project).unwrap());
    let build = project.join("app/build.gradle");
    let content = std::fs::read_to_string(&build).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(&build, format!("{content}\n// modified")).unwrap();
    assert!(staleness::is_stale(&project).unwrap());
    cli::sync::run_with_java_home(&project, false, Some(&java)).unwrap();
    assert!(!staleness::is_stale(&project).unwrap());
}

#[test]
fn outdated_index_requires_sync_then_rebuilds_once() {
    let java = require_jdk!("21");
    let (_temp, project) = common::fresh_project("8.14");
    std::fs::write(project.join("settings.gradle"), "include ':lib'\n").unwrap();
    let initial = cli::sync::run_with_java_home(&project, false, Some(&java)).unwrap();
    let marker = project.join(".classpath-surfer/index/version");
    let previous_version = (classpath_surfer::index::compat::INDEX_VERSION - 1).to_string();
    std::fs::write(&marker, &previous_version).unwrap();
    let error = cli::require_index(&project).unwrap_err();
    let error = error.downcast::<CliError>().unwrap();
    assert_eq!(error.error_code, "INDEX_OUTDATED");
    assert_eq!(
        error.suggested_command.as_deref(),
        Some("classpath-surfer sync")
    );

    let bad_home = project.join("missing-jdk");
    assert!(cli::sync::run_with_java_home(&project, false, Some(&bad_home)).is_err());
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), previous_version);
    let rebuilt = cli::sync::run_with_java_home(&project, false, Some(&java)).unwrap();
    assert_eq!(rebuilt.mode, "full");
    assert_eq!(rebuilt.symbols_indexed, initial.symbols_indexed);
    assert_eq!(
        cli::sync::run_with_java_home(&project, false, Some(&java))
            .unwrap()
            .mode,
        "up_to_date"
    );
}

#[test]
fn exact_classpaths_select_versions_for_find_and_show() {
    let java = require_jdk!("21");
    let (_temp, project) = common::fresh_project("8.14");
    std::fs::write(
        project.join("settings.gradle"),
        "rootProject.name='versions'\ninclude ':app'\n",
    )
    .unwrap();
    std::fs::write(
        project.join("app/build.gradle"),
        "plugins { id 'java' }\nrepositories { mavenCentral() }\ndependencies {\n\
         compileOnly 'com.google.code.gson:gson:2.10.1'\n\
         runtimeOnly 'com.google.code.gson:gson:2.11.0'\n}\n",
    )
    .unwrap();
    cli::sync::run_with_java_home(&project, true, Some(&java)).unwrap();

    let manifest = common::read_manifest(&project);
    let gson: Vec<_> = manifest
        .artifacts
        .iter()
        .filter(|artifact| artifact.gav.contains(":gson:"))
        .collect();
    assert_eq!(gson.len(), 2);
    for artifact in gson {
        let source = artifact
            .source_jar_path
            .as_ref()
            .expect("every version needs sources");
        let version = artifact.gav.rsplit(':').next().unwrap();
        assert!(
            source.ends_with(format!("gson-{version}-sources.jar")),
            "{source:?}"
        );
    }

    for (classpath, version) in [
        (":app:compileClasspath", "2.10.1"),
        (":app:runtimeClasspath", "2.11.0"),
    ] {
        let output = cli::find::run(
            &project,
            &SearchQuery::with_types("com.google.gson.Gson", &[SymbolKind::Class]),
            Some(classpath),
        )
        .unwrap();
        assert_eq!(output.results.len(), 1);
        assert!(output.results[0].gav.ends_with(version));
    }

    let all = cli::find::run(&project, &SearchQuery::simple("com.google.gson.Gson"), None).unwrap();
    assert_eq!(all.total_matches, 2);
    for row in all.results {
        let mut options = cli::show::ShowOptions {
            fqn: "com.google.gson.Gson#fromJson(java.lang.String,java.lang.Class)",
            classpath: None,
            gav: &row.gav,
            lines: None,
            decompiler: Decompiler::Cfr,
            decompiler_jar: None,
            no_decompile: true,
        };
        let selected = cli::show::run(&project, &options).unwrap();
        assert_eq!(selected.gav, row.gav);
        options.classpath = Some(if row.classpaths[0].ends_with("compileClasspath") {
            ":app:runtimeClasspath"
        } else {
            ":app:compileClasspath"
        });
        let error = cli::show::run(&project, &options).unwrap_err();
        assert_eq!(
            error.downcast_ref::<CliError>().unwrap().error_code,
            "SYMBOL_NOT_FOUND"
        );
    }
    // Two local files with the same name share a coordinate but remain distinct matches.
    for (index, artifact) in manifest
        .artifacts
        .iter()
        .filter(|a| a.gav.contains(":gson:"))
        .enumerate()
    {
        let dir = project.join(format!("app/{index}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(&artifact.jar_path, dir.join("same.jar")).unwrap();
    }
    std::fs::write(
        project.join("app/build.gradle"),
        "plugins { id 'java' }\ndependencies { compileOnly files('0/same.jar')
 runtimeOnly files('1/same.jar') }",
    )
    .unwrap();
    cli::sync::run_with_java_home(&project, false, Some(&java)).unwrap();
    let matches =
        cli::find::run(&project, &SearchQuery::simple("com.google.gson.Gson"), None).unwrap();
    assert_eq!(matches.results.len(), 2);
    assert_ne!(matches.results[0].jar, matches.results[1].jar);
    assert!(
        matches.results.iter().all(|g| g.gav == "local:same.jar"
            && g.source_jar.is_none()
            && g.source_path.is_empty())
    );
    let tsv = common::cli_cmd(&project)
        .args(["find", "com.google.gson.Gson"])
        .output()
        .unwrap();
    assert!(tsv.status.success());
    let text = String::from_utf8(tsv.stdout).unwrap();
    assert_eq!(text.lines().count(), 2);
    for line in text.lines() {
        let columns: Vec<_> = line.split('\t').collect();
        assert_eq!(columns.len(), 8);
        assert_eq!(&columns[6..], &["", ""]);
    }
    let options = cli::show::ShowOptions {
        fqn: "com.google.gson.Gson",
        gav: "local:same.jar",
        classpath: None,
        lines: None,
        decompiler: Decompiler::Cfr,
        decompiler_jar: None,
        no_decompile: true,
    };
    let err = cli::show::run(&project, &options).unwrap_err();
    let commands = &err.downcast_ref::<CliError>().unwrap().suggested_commands;
    assert_eq!(commands.len(), 2);
    for cp in [":app:compileClasspath", ":app:runtimeClasspath"] {
        assert!(commands.contains(&format!(
            "classpath-surfer show local:same.jar com.google.gson.Gson --classpath {cp}"
        )));
    }
}

#[test]
fn java_library_class_directories_are_not_indexed_as_jars() {
    let java = require_jdk!("21");
    let (_temp, project) = common::fresh_project("8.14");
    std::fs::write(
        project.join("settings.gradle"),
        "rootProject.name='project-dependencies'\ninclude ':app', ':lib'\n",
    )
    .unwrap();
    std::fs::write(
        project.join("lib/build.gradle"),
        "plugins { id 'java-library' }\nrepositories { mavenCentral() }\n\
         dependencies { api 'org.apache.commons:commons-lang3:3.17.0' }\n",
    )
    .unwrap();
    std::fs::write(
        project.join("app/build.gradle"),
        "plugins { id 'java' }\nrepositories { mavenCentral() }\n\
         dependencies { implementation project(':lib') }\n",
    )
    .unwrap();
    let sources = project.join("lib/src/main/java/example/lib");
    std::fs::create_dir_all(&sources).unwrap();
    std::fs::write(
        sources.join("Library.java"),
        "package example.lib; public class Library {}\n",
    )
    .unwrap();
    let build = std::process::Command::new(project.join("gradlew"))
        .current_dir(&project)
        .env("JAVA_HOME", &java)
        .args([":lib:jar", ":app:classes", "--quiet"])
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    assert!(project.join("lib/build/classes/java/main").is_dir());
    assert!(project.join("lib/build/libs/lib.jar").is_file());

    // This used to fail while opening build/classes/java/main as a ZIP/JAR.
    cli::sync::run_with_java_home(&project, true, Some(&java)).unwrap();
    let manifest = common::read_manifest(&project);
    assert!(
        manifest
            .artifacts
            .iter()
            .all(|artifact| artifact.jar_path.is_file())
    );
    assert!(manifest.artifacts.iter().all(|artifact| {
        !artifact
            .jar_path
            .to_string_lossy()
            .contains("build/classes")
    }));
    assert!(
        manifest
            .artifacts
            .iter()
            .all(|artifact| !artifact.gav.starts_with("local:")),
        "project components must be excluded even when their runtime JAR exists"
    );
    let transitive = cli::find::run(
        &project,
        &SearchQuery::with_types("org.apache.commons.lang3.StringUtils", &[SymbolKind::Class]),
        Some(":app:compileClasspath"),
    )
    .unwrap();
    assert_eq!(transitive.results.len(), 1);
}

#[test]
fn configuration_changes_trigger_gradle_reexport() {
    let java = require_jdk!("21");
    let (_temp, project) = common::fresh_project("8.14");
    std::fs::write(project.join("settings.gradle"), "include ':app'\n").unwrap();
    std::fs::write(
        project.join("app/build.gradle"),
        "plugins { id 'java' }\nrepositories { mavenCentral() }\ndependencies {\n\
         implementation 'com.google.code.gson:gson:2.11.0'\n\
         testImplementation 'org.apache.commons:commons-lang3:3.17.0'\n}\n",
    )
    .unwrap();
    cli::sync::run_with_java_home(&project, true, Some(&java)).unwrap();
    assert!(
        !common::read_manifest(&project)
            .classpaths
            .contains_key(":app:testCompileClasspath")
    );

    let mut config = classpath_surfer::config::Config::load(&project).unwrap();
    config.configurations = [
        "compileClasspath",
        "runtimeClasspath",
        "testCompileClasspath",
        "testRuntimeClasspath",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    config.save(&project).unwrap();

    // Changing only config.json must not be treated as a fresh no-op.
    let output = cli::sync::run_with_java_home(&project, false, Some(&java)).unwrap();
    assert_eq!(output.mode, "incremental");
    let manifest = common::read_manifest(&project);
    assert!(
        manifest
            .classpaths
            .contains_key(":app:testCompileClasspath")
    );
    assert!(
        manifest
            .classpaths
            .contains_key(":app:testRuntimeClasspath")
    );
    let test_symbols = cli::find::run(
        &project,
        &SearchQuery::with_types("org.apache.commons.lang3.StringUtils", &[SymbolKind::Class]),
        Some(":app:testCompileClasspath"),
    )
    .unwrap();
    assert_eq!(test_symbols.results.len(), 1);
    assert_eq!(
        cli::sync::run_with_java_home(&project, false, Some(&java))
            .unwrap()
            .mode,
        "up_to_date"
    );
}

#[test]
fn resolution_failures_are_recorded_and_never_become_empty_results() {
    let java = require_jdk!("21");
    let (_temp, project) = common::fresh_project("8.14");
    std::fs::write(project.join("settings.gradle"), "include ':app'\n").unwrap();
    std::fs::write(
        project.join("app/build.gradle"),
        "plugins { id 'java' }\nrepositories { mavenCentral() }\n\
         dependencies { implementation 'example.classpath-surfer:does-not-exist:1.0' }\n",
    )
    .unwrap();
    let sync = cli::sync::run_with_java_home(&project, true, Some(&java)).unwrap();
    assert!(
        sync.failures
            .iter()
            .any(|failure| failure.classpath == ":app:compileClasspath")
    );
    let manifest = common::read_manifest(&project);
    assert!(!manifest.failures.is_empty());

    let error = cli::find::run(
        &project,
        &SearchQuery::simple("Anything"),
        Some(":app:compileClasspath"),
    )
    .unwrap_err();
    assert_eq!(
        error.downcast_ref::<CliError>().unwrap().error_code,
        "CLASSPATH_RESOLUTION_FAILED"
    );
}
