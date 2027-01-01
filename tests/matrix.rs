mod common;

use classpath_surfer::index::reader::IndexReader;
use classpath_surfer::model::{SearchQuery, SymbolKind};
use common::require_jdk;

// ---------------------------------------------------------------------------
// Matrix test runner
// ---------------------------------------------------------------------------

fn run_matrix_test(java_home: &std::path::Path, jdk_version: &str, gradle_version: &str) {
    eprintln!(
        "=== Matrix test: JDK {jdk_version} ({}), Gradle {gradle_version} ===",
        java_home.display()
    );

    let temp = tempfile::tempdir().unwrap();
    let project_dir = common::copy_fixture_project(temp.path());

    // Set the desired Gradle version
    common::set_gradle_version(&project_dir, gradle_version);

    // Sync performs first-time setup with the selected JAVA_HOME.
    common::refresh_with_java_home(&project_dir, java_home);

    // Open the index and verify search results
    let index_dir = project_dir.join(".classpath-surfer/index");
    let reader = IndexReader::open(&index_dir).expect("index should be readable");

    // ImmutableList (guava, app module)
    let (results, _count, _) = reader
        .search(&SearchQuery {
            limit: 10,
            ..SearchQuery::with_types("ImmutableList", &[SymbolKind::Class])
        })
        .expect("search should succeed");
    assert!(
        !results.is_empty(),
        "ImmutableList should be found (guava dependency in :app)"
    );

    // StringUtils (commons-lang3, lib module)
    let (results, _count, _) = reader
        .search(&SearchQuery {
            limit: 10,
            ..SearchQuery::with_types("StringUtils", &[SymbolKind::Class])
        })
        .expect("search should succeed");
    assert!(
        !results.is_empty(),
        "StringUtils should be found (commons-lang3 dependency in :lib)"
    );

    // Gson (gson, app module)
    let (results, _count, _) = reader
        .search(&SearchQuery {
            limit: 10,
            ..SearchQuery::with_types("Gson", &[SymbolKind::Class])
        })
        .expect("search should succeed");
    assert!(
        !results.is_empty(),
        "Gson should be found (gson dependency in :app)"
    );

    // Verify symbol count is reasonable
    let count = reader.count_symbols().unwrap();
    assert!(
        count > 100,
        "Expected at least 100 symbols from guava+gson+commons-lang3, got {count}"
    );

    // Verify manifest has source JAR info
    let manifest = common::read_manifest(&project_dir);
    let deps = &manifest.artifacts;
    let has_source = deps.iter().any(|d| d.source_jar_path.is_some());
    assert!(
        has_source,
        "At least one dependency should have a source JAR"
    );

    // --- Kotlin metadata verification ---

    // 1. Kotlin class should be searchable
    let (results, _count, _) = reader
        .search(&SearchQuery {
            limit: 10,
            ..SearchQuery::with_types("CoroutineScope", &[SymbolKind::Class])
        })
        .expect("search should succeed");
    assert!(
        !results.is_empty(),
        "CoroutineScope should be found (kotlinx-coroutines dependency in :app)"
    );

    // 2. source_language should be "kotlin"
    let scope_result = &results[0];
    assert_eq!(
        scope_result
            .source_language
            .map(|l| l.to_string())
            .as_deref(),
        Some("kotlin"),
        "CoroutineScope source_language should be 'kotlin'"
    );

    // 3. kotlin_signature_display should be populated
    assert!(
        scope_result.signature.kotlin.is_some(),
        "CoroutineScope should have kotlin signature"
    );

    // 4. Kotlin methods should be searchable with signatures
    let (results, _count, _) = reader
        .search(&SearchQuery {
            limit: 100,
            ..SearchQuery::with_types("cancel", &[SymbolKind::Method])
        })
        .expect("search should succeed");
    let kotlin_methods: Vec<_> = results
        .iter()
        .filter(|r| {
            r.source_language.map(|l| l.to_string()).as_deref() == Some("kotlin")
                && r.fqn.contains("kotlinx.coroutines")
        })
        .collect();
    assert!(
        !kotlin_methods.is_empty(),
        "Should find Kotlin methods from kotlinx-coroutines"
    );

    // 5. Kotlin method signatures should contain 'fun' keyword
    let has_fun_keyword = kotlin_methods
        .iter()
        .any(|r| r.signature.kotlin.as_deref().unwrap_or("").contains("fun"));
    assert!(
        has_fun_keyword,
        "Kotlin method signatures should contain 'fun' keyword"
    );

    eprintln!(
        "=== Matrix test passed: JDK {jdk_version}, Gradle {gradle_version} ({count} symbols) ==="
    );
}

// ---------------------------------------------------------------------------
// Matrix tests
// ---------------------------------------------------------------------------

#[test]
fn jdk17_gradle7() {
    let java_home = require_jdk!("17");
    run_matrix_test(&java_home, "17", "7.6.4");
}

#[test]
fn jdk17_gradle8_5() {
    let java_home = require_jdk!("17");
    run_matrix_test(&java_home, "17", "8.5");
}

#[test]
fn jdk17_gradle8_14() {
    let java_home = require_jdk!("17");
    run_matrix_test(&java_home, "17", "8.14");
}

#[test]
fn jdk21_gradle8_5() {
    let java_home = require_jdk!("21");
    run_matrix_test(&java_home, "21", "8.5");
}

#[test]
fn jdk21_gradle8_14() {
    let java_home = require_jdk!("21");
    run_matrix_test(&java_home, "21", "8.14");
}

// Exercise the Boot plugin, its native Gradle BOM and a runtime-only dependency.
// Use a JVM subproject under a non-JVM root, with configuration caching enabled.
fn run_boot_test(java_home: &std::path::Path, gradle: &str, boot: &str) {
    let temp = tempfile::tempdir().unwrap();
    let project = common::copy_fixture_project(temp.path());
    common::set_gradle_version(&project, gradle);
    std::fs::write(
        project.join("settings.gradle"),
        "rootProject.name = 'boot-test'\ninclude ':service'\n",
    )
    .unwrap();
    let service = project.join("service");
    std::fs::create_dir(&service).unwrap();
    let build = r#"
plugins {
    java
    id("org.springframework.boot") version "BOOT_VERSION"
}
dependencies {
    implementation(platform(org.springframework.boot.gradle.plugin.SpringBootPlugin.BOM_COORDINATES))
    implementation("org.springframework.boot:spring-boot-starter-webmvc")
    runtimeOnly("com.h2database:h2")
}
"#;
    std::fs::write(
        service.join("build.gradle.kts"),
        build.replace("BOOT_VERSION", boot),
    )
    .unwrap();
    let isolation = match gradle {
        "9.9.4" => "org.gradle.isolated-projects=true",
        "9.0.0" => "org.gradle.unsafe.isolated-projects=true",
        _ => "",
    };
    let properties = format!(
        "org.gradle.configuration-cache=true\norg.gradle.configuration-cache.problems=fail\n{isolation}\n"
    );
    std::fs::write(project.join("gradle.properties"), &properties).unwrap();
    let run = |args: &[&str]| {
        let output = common::cli_cmd(&project)
            .env("JAVA_HOME", java_home)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Gradle {gradle}, Boot {boot}, {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    for args in [&["sync"][..], &["sync", "--rebuild"]] {
        run(args);
        let reader = IndexReader::open(&project.join(".classpath-surfer/index")).unwrap();
        let find = |name: &str| {
            let (rows, count, _) = reader
                .search(&SearchQuery::with_types(name, &[SymbolKind::Class]))
                .unwrap();
            assert_eq!(count, 1, "Gradle {gradle}, Boot {boot}: {name}");
            rows.into_iter().next().unwrap()
        };
        let application = find("org.springframework.boot.SpringApplication");
        assert_eq!(
            application.gav,
            format!("org.springframework.boot:spring-boot:{boot}")
        );
        assert_eq!(application.source, "source_jar");
        let manifest = common::read_manifest(&project);
        let in_classpath = |jar: &str, classpath: &str| {
            manifest
                .selected_artifacts(Some(classpath))
                .unwrap()
                .iter()
                .any(|artifact| artifact.jar_key() == jar)
        };
        assert!(in_classpath(&application.jar, ":service:compileClasspath"));
        assert!(in_classpath(&application.jar, ":service:runtimeClasspath"));
        find("org.springframework.web.servlet.DispatcherServlet");
        let h2 = find("org.h2.Driver");
        assert!(!in_classpath(&h2.jar, ":service:compileClasspath"));
        assert!(in_classpath(&h2.jar, ":service:runtimeClasspath"));
    }
    assert_eq!(
        std::fs::read_to_string(project.join("gradle.properties")).unwrap(),
        properties
    );
}

#[test]
fn jdk17_gradle9_0_boot4_0() {
    run_boot_test(&require_jdk!("17"), "9.0.0", "4.0.11");
}

#[test]
fn jdk21_gradle9_9_boot4_2() {
    run_boot_test(&require_jdk!("21"), "9.9.4", "4.2.1");
}

#[test]
fn jdk21_gradle8_14_boot4_0() {
    run_boot_test(&require_jdk!("21"), "8.14", "4.0.11");
}

fn run_composite_test(java_home: &std::path::Path, gradle: &str) {
    use classpath_surfer::staleness;
    let properties = if gradle.starts_with("7.") {
        "org.gradle.unsafe.configuration-cache=true\n"
    } else {
        "org.gradle.configuration-cache=true\n"
    };
    let temp = tempfile::tempdir().unwrap();
    let project_dir = common::copy_fixture_project(temp.path());
    common::set_gradle_version(&project_dir, gradle);
    std::fs::write(project_dir.join("gradle.properties"), properties).unwrap();
    let included = project_dir.join("tools");
    std::fs::create_dir_all(included.join("lib")).unwrap();
    std::fs::write(
        included.join("settings.gradle"),
        "rootProject.name = 'tools'\ninclude ':lib'\n",
    )
    .unwrap();
    std::fs::write(
        included.join("lib/build.gradle"),
        "plugins { id 'java' }\nrepositories { mavenCentral() }\n\
         dependencies { implementation 'com.google.code.gson:gson:2.11.0' }\n",
    )
    .unwrap();
    std::fs::write(
        project_dir.join("settings.gradle"),
        "rootProject.name = 'main'\ninclude ':lib'\nincludeBuild 'tools'\n",
    )
    .unwrap();
    let output = common::cli_cmd(&project_dir)
        .env("JAVA_HOME", java_home)
        .args(["sync"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let lookup = || {
        let reader = IndexReader::open(&project_dir.join(".classpath-surfer/index")).unwrap();
        reader
            .search(&SearchQuery::with_types(
                "com.google.gson.Gson",
                &[SymbolKind::Class],
            ))
            .unwrap()
            .1
    };
    assert_eq!(lookup(), 1);
    assert!(!staleness::is_stale(&project_dir).unwrap());
    let manifest = common::read_manifest(&project_dir);
    assert!(manifest.classpaths.contains_key(":lib:compileClasspath"));
    assert!(
        manifest
            .classpaths
            .contains_key(":tools:lib:compileClasspath")
    );
    assert!(
        manifest
            .artifacts
            .iter()
            .any(|artifact| artifact.gav.contains(":gson:"))
    );
    assert!(
        !project_dir
            .join(".gradle/init.d/classpath-surfer.gradle")
            .exists()
    );
    assert_eq!(
        std::fs::read_to_string(project_dir.join("gradle.properties")).unwrap(),
        properties
    );

    // Removing the only JVM plugin from the included build should evict Gson.
    std::fs::rename(
        included.join("lib/build.gradle"),
        included.join("lib/old.gradle"),
    )
    .unwrap();
    assert!(staleness::is_stale(&project_dir).unwrap());
    let refresh = common::cli_cmd(&project_dir)
        .env("JAVA_HOME", java_home)
        .args(["sync"])
        .output()
        .unwrap();
    assert!(
        refresh.status.success(),
        "{}",
        String::from_utf8_lossy(&refresh.stderr)
    );
    assert_eq!(lookup(), 0);
    let reader = IndexReader::open(&project_dir.join(".classpath-surfer/index")).unwrap();
    assert!(
        reader
            .search(&SearchQuery::with_types(
                "org.apache.commons.lang3.StringUtils",
                &[SymbolKind::Class]
            ))
            .unwrap()
            .1
            > 0
    );
}

#[test]
fn jdk11_gradle7_0_composite() {
    run_composite_test(&require_jdk!("11"), "7.0");
}

#[test]
fn jdk17_gradle8_0_composite() {
    run_composite_test(&require_jdk!("17"), "8.0");
}

#[test]
fn jdk21_gradle8_14_composite() {
    run_composite_test(&require_jdk!("21"), "8.14");
}

#[test]
fn jdk21_gradle9_9_composite() {
    run_composite_test(&require_jdk!("21"), "9.9.4");
}
