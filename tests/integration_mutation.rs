mod common;

use classpath_surfer::cli;
use classpath_surfer::index::reader::IndexReader;
use classpath_surfer::model::{SearchQuery, SymbolKind};
use classpath_surfer::staleness;
use common::require_jdk;

// ---------------------------------------------------------------------------
// Tests that modify the project (each needs its own fresh copy)
// ---------------------------------------------------------------------------

#[test]
fn incremental_indexing() {
    let java_home = require_jdk!("21");
    let (_temp, project_dir) = common::fresh_project("8.14");

    // 1. Full refresh
    common::refresh_with_java_home(&project_dir, &java_home);

    let index_dir = project_dir.join(".classpath-surfer/index");
    let reader = IndexReader::open(&index_dir).unwrap();
    let initial_count = reader.count_symbols().unwrap();
    assert!(initial_count > 0);

    // Verify Gson is found
    let (results, _count, _) = reader
        .search(&SearchQuery {
            limit: 10,
            ..SearchQuery::with_types("Gson", &[SymbolKind::Class])
        })
        .unwrap();
    assert!(!results.is_empty(), "Gson should be found before removal");
    drop(reader);

    // 2. Remove gson from app/build.gradle
    let app_build = project_dir.join("app/build.gradle");
    let content = std::fs::read_to_string(&app_build).unwrap();
    let new_content = content
        .lines()
        .filter(|l| !l.contains("gson"))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&app_build, new_content).unwrap();

    // 3. Incremental refresh (not full)
    let configs = common::default_configurations();
    cli::refresh::run_with_java_home(&project_dir, &configs, false, Some(&java_home), 300)
        .expect("incremental refresh should succeed");

    // 4. Verify Gson is gone, ImmutableList still present
    let reader = IndexReader::open(&index_dir).unwrap();

    let (results, _count, _) = reader
        .search(&SearchQuery {
            limit: 10,
            ..SearchQuery::with_types("Gson", &[SymbolKind::Class])
        })
        .unwrap();
    assert!(
        results.is_empty(),
        "Gson should NOT be found after removing dependency"
    );

    let (results, _count, _) = reader
        .search(&SearchQuery {
            limit: 10,
            ..SearchQuery::with_types("ImmutableList", &[SymbolKind::Class])
        })
        .unwrap();
    assert!(
        !results.is_empty(),
        "ImmutableList should still be found after incremental update"
    );

    let new_count = reader.count_symbols().unwrap();
    assert!(
        new_count < initial_count,
        "Symbol count should decrease after removing gson ({new_count} >= {initial_count})"
    );
}

#[test]
fn staleness_detection() {
    let java_home = require_jdk!("21");
    let (_temp, project_dir) = common::fresh_project("8.14");

    // Need a full refresh first to establish staleness baseline
    common::refresh_with_java_home(&project_dir, &java_home);

    assert!(
        !staleness::is_stale(&project_dir).unwrap(),
        "Should NOT be stale right after refresh"
    );

    // Modify build.gradle -> stale
    let build_file = project_dir.join("app/build.gradle");
    let content = std::fs::read_to_string(&build_file).unwrap();
    // Touch the file with a small delay to ensure mtime changes
    std::thread::sleep(std::time::Duration::from_secs(1));
    std::fs::write(&build_file, format!("{content}\n// modified")).unwrap();

    assert!(
        staleness::is_stale(&project_dir).unwrap(),
        "Should be stale after modifying build.gradle"
    );

    // Refresh again -> not stale
    common::refresh_with_java_home(&project_dir, &java_home);
    assert!(
        !staleness::is_stale(&project_dir).unwrap(),
        "Should NOT be stale after second refresh"
    );
}

#[test]
fn clean_then_status() {
    let java_home = require_jdk!("21");
    let (_temp, project_dir) = common::fresh_project("8.14");
    common::refresh_with_java_home(&project_dir, &java_home);

    cli::clean::run(&project_dir).expect("clean should succeed");

    let status = cli::status::run(&project_dir).expect("status after clean should succeed");
    assert!(status.initialized);
    assert!(!status.has_index);
    assert!(status.indexed_symbols.is_none());
}

#[test]
fn clean_idempotent() {
    let java_home = require_jdk!("21");
    let (_temp, project_dir) = common::fresh_project("8.14");
    common::refresh_with_java_home(&project_dir, &java_home);

    cli::clean::run(&project_dir).expect("first clean should succeed");
    cli::clean::run(&project_dir).expect("second clean should succeed (idempotent)");
}

#[test]
fn index_version_mismatch_forces_one_full_rebuild() {
    use classpath_surfer::error::CliError;
    use classpath_surfer::index::compat::INDEX_VERSION;

    let java_home = require_jdk!("21");
    let (_temp, project) = common::fresh_project("8.14");
    // Keep the dependency graph identical throughout each migration.
    std::fs::write(project.join("settings.gradle"), "include ':lib'\n").unwrap();
    let configs = common::default_configurations();
    let refresh = || {
        cli::refresh::run_with_java_home(&project, &configs, false, Some(&java_home), 300).unwrap()
    };
    let initial = refresh();
    assert!(initial.symbols_indexed > 0);
    let marker = project.join(".classpath-surfer/index/version");
    for stored in [None, Some(INDEX_VERSION - 1)] {
        match stored {
            None => std::fs::remove_file(&marker).unwrap(),
            Some(v) => std::fs::write(&marker, v.to_string()).unwrap(),
        }
        let status = cli::status::run(&project).unwrap();
        assert!(status.has_index && status.is_stale);
        assert_eq!(status.index_version, stored);
        assert_eq!(status.required_index_version, INDEX_VERSION);
        assert!(staleness::is_stale(&project).unwrap());
        for error in [
            cli::require_index(&project),
            cli::require_manifest(&project),
        ] {
            let err = error.unwrap_err().downcast::<CliError>().unwrap();
            assert_eq!(err.error_code, "INDEX_OUTDATED");
            assert_eq!(
                err.suggested_command.as_deref(),
                Some("classpath-surfer index refresh")
            );
        }
        if stored.is_none() {
            // A failed export must not mark the legacy index as current.
            let bad_home = project.join("missing-jdk");
            assert!(
                cli::refresh::run_with_java_home(&project, &configs, false, Some(&bad_home), 30)
                    .is_err()
            );
            assert!(!marker.exists());
        }
        let rebuilt = refresh();
        assert_eq!(rebuilt.mode, "full");
        assert_eq!(rebuilt.symbols_indexed, initial.symbols_indexed);
        let status = cli::status::run(&project).unwrap();
        assert_eq!(status.index_version, Some(INDEX_VERSION));
        assert_eq!(status.indexed_symbols, Some(initial.symbols_indexed));
        assert!(!status.is_stale);
        assert_eq!(refresh().mode, "up_to_date");
    }
}
