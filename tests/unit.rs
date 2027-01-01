use std::path::PathBuf;

use classpath_surfer::cli;
use classpath_surfer::error::CliError;
use classpath_surfer::model::SearchQuery;

// ---------------------------------------------------------------------------
// Pure logic tests (no JDK/Gradle required)
// ---------------------------------------------------------------------------

#[test]
fn manifest_diff() {
    use classpath_surfer::manifest::diff::compute_diff;
    use classpath_surfer::manifest::{
        ClasspathManifest, ConfigurationManifest, DependencyInfo, ModuleManifest,
    };

    let make_dep = |group: &str, artifact: &str, version: &str| DependencyInfo {
        group: group.to_string(),
        artifact: artifact.to_string(),
        version: version.to_string(),
        jar_path: PathBuf::from("/fake.jar"),
        source_jar_path: None,
        classpath: "compile".to_string(),
    };

    let manifest_a = ClasspathManifest {
        gradle_version: "8.14".to_string(),
        extraction_timestamp: "2024-01-01".to_string(),
        modules: vec![ModuleManifest {
            module_path: ":app".to_string(),
            configurations: vec![ConfigurationManifest {
                name: "compileClasspath".to_string(),
                dependencies: vec![
                    make_dep("com.google.guava", "guava", "33.4.0-jre"),
                    make_dep("com.google.code.gson", "gson", "2.11.0"),
                ],
            }],
        }],
    };

    let manifest_b = ClasspathManifest {
        gradle_version: "8.14".to_string(),
        extraction_timestamp: "2024-01-02".to_string(),
        modules: vec![ModuleManifest {
            module_path: ":app".to_string(),
            configurations: vec![ConfigurationManifest {
                name: "compileClasspath".to_string(),
                dependencies: vec![
                    make_dep("com.google.guava", "guava", "33.4.0-jre"),
                    make_dep("org.apache.commons", "commons-lang3", "3.17.0"),
                ],
            }],
        }],
    };

    let diff = compute_diff(&manifest_b, &manifest_a);
    assert!(
        diff.added
            .contains("org.apache.commons:commons-lang3:3.17.0")
    );
    assert!(diff.removed.contains("com.google.code.gson:gson:2.11.0"));
    assert!(diff.unchanged.contains("com.google.guava:guava:33.4.0-jre"));
}

#[test]
fn manifest_merge_dedup() {
    use classpath_surfer::manifest::merge::deduplicate;
    use classpath_surfer::manifest::{
        ClasspathManifest, ConfigurationManifest, DependencyInfo, ModuleManifest,
    };

    let dep = DependencyInfo {
        group: "com.google.guava".to_string(),
        artifact: "guava".to_string(),
        version: "33.4.0-jre".to_string(),
        jar_path: PathBuf::from("/fake.jar"),
        source_jar_path: None,
        classpath: "compile".to_string(),
    };

    let manifest = ClasspathManifest {
        gradle_version: "8.14".to_string(),
        extraction_timestamp: "2024-01-01".to_string(),
        modules: vec![
            ModuleManifest {
                module_path: ":app".to_string(),
                configurations: vec![ConfigurationManifest {
                    name: "compileClasspath".to_string(),
                    dependencies: vec![dep.clone()],
                }],
            },
            ModuleManifest {
                module_path: ":lib".to_string(),
                configurations: vec![ConfigurationManifest {
                    name: "compileClasspath".to_string(),
                    dependencies: vec![dep.clone()],
                }],
            },
        ],
    };

    let unique = deduplicate(&manifest);
    assert_eq!(
        unique.len(),
        1,
        "Same GAV appearing in two modules should be deduplicated"
    );
    assert_eq!(unique[0].gav(), "com.google.guava:guava:33.4.0-jre");
}

#[test]
fn init_idempotent() {
    let temp = tempfile::tempdir().unwrap();
    let project_dir = temp.path().join("project");
    std::fs::create_dir_all(&project_dir).unwrap();

    // Write a minimal settings.gradle so it looks like a project
    std::fs::write(
        project_dir.join("settings.gradle"),
        "rootProject.name = 'test'\n",
    )
    .unwrap();

    // First init
    cli::init::install(&project_dir).expect("first init should succeed");
    let config1 =
        std::fs::read_to_string(project_dir.join(".classpath-surfer/config.json")).unwrap();

    // Second init (idempotent)
    cli::init::install(&project_dir).expect("second init should succeed");
    let config2 =
        std::fs::read_to_string(project_dir.join(".classpath-surfer/config.json")).unwrap();

    assert_eq!(config1, config2, "Init should be idempotent");

    // .gitignore should only have one entry
    let gitignore = std::fs::read_to_string(project_dir.join(".gitignore")).unwrap();
    let entry_count = gitignore
        .lines()
        .filter(|l| l.trim() == ".classpath-surfer/")
        .count();
    assert_eq!(
        entry_count, 1,
        ".gitignore should not have duplicate entries"
    );
}

#[test]
fn clean_command() {
    let temp = tempfile::tempdir().unwrap();
    let project_dir = temp.path().join("project");
    let surfer_dir = project_dir.join(".classpath-surfer");
    std::fs::create_dir_all(surfer_dir.join("index")).unwrap();

    // Create fake files that clean should remove
    std::fs::write(surfer_dir.join("indexed-manifest.json"), "{}").unwrap();
    std::fs::write(surfer_dir.join("lockfile-hash"), "abc123").unwrap();
    std::fs::write(surfer_dir.join("build-file-mtimes.json"), "{}").unwrap();
    std::fs::write(surfer_dir.join("index/meta.json"), "{}").unwrap();

    cli::clean::run(&project_dir).expect("clean should succeed");

    assert!(
        !surfer_dir.join("index").exists(),
        "index dir should be removed"
    );
    assert!(
        !surfer_dir.join("indexed-manifest.json").exists(),
        "indexed manifest should be removed"
    );
    assert!(
        !surfer_dir.join("lockfile-hash").exists(),
        "lockfile hash should be removed"
    );
    assert!(
        !surfer_dir.join("build-file-mtimes.json").exists(),
        "build file mtimes should be removed"
    );

    // surfer_dir itself should still exist
    assert!(surfer_dir.exists(), ".classpath-surfer dir should remain");
}

// ---------------------------------------------------------------------------
// Glob pattern matching
// ---------------------------------------------------------------------------

#[test]
fn glob_pattern_exact_match() {
    assert!(cli::matches_glob_pattern(
        "com.google.guava:guava:33.0-jre",
        "com.google.guava:guava:33.0-jre"
    ));
    assert!(!cli::matches_glob_pattern(
        "com.google.guava:guava:33.0-jre",
        "com.google.guava:guava:34.0-jre"
    ));
}

#[test]
fn glob_pattern_wildcard_version() {
    assert!(cli::matches_glob_pattern(
        "com.google.guava:guava:33.0-jre",
        "com.google.guava:guava:*"
    ));
    assert!(!cli::matches_glob_pattern(
        "io.netty:netty-all:4.1",
        "com.google.guava:guava:*"
    ));
}

#[test]
fn glob_pattern_wildcard_group() {
    assert!(cli::matches_glob_pattern(
        "com.google.guava:guava:33.0-jre",
        "com.google.*:*"
    ));
    assert!(cli::matches_glob_pattern(
        "com.google.code.gson:gson:2.11",
        "com.google.*:*"
    ));
    assert!(!cli::matches_glob_pattern(
        "io.netty:netty-all:4.1",
        "com.google.*:*"
    ));
}

#[test]
fn glob_pattern_wildcard_artifact() {
    assert!(cli::matches_glob_pattern(
        "io.netty:netty-all:4.1",
        "*:netty-*:*"
    ));
    assert!(!cli::matches_glob_pattern(
        "com.google.guava:guava:33.0",
        "*:netty-*:*"
    ));
}

#[test]
fn glob_pattern_star_only() {
    assert!(cli::matches_glob_pattern(
        "com.google.guava:guava:33.0-jre",
        "*"
    ));
}

#[test]
fn glob_pattern_question_mark() {
    assert!(cli::matches_glob_pattern(
        "com.google.guava:guava:33.0-jre",
        "com.google.?uava:guava:*"
    ));
    assert!(!cli::matches_glob_pattern(
        "com.google.guava:guava:33.0-jre",
        "com.google.?:guava:*"
    ));
    assert!(cli::matches_glob_pattern(
        "io.netty:netty-all:4.1",
        "*:netty-?ll:*"
    ));
}

use classpath_surfer::model::{GlobShape, classify_glob, reverse_str};

// ---------------------------------------------------------------------------
// Glob shape classification
// ---------------------------------------------------------------------------

#[test]
fn classify_glob_prefix() {
    assert_eq!(classify_glob("Foo*"), GlobShape::Prefix);
    assert_eq!(classify_glob("com.google.*"), GlobShape::Prefix);
    assert_eq!(classify_glob("Foo?"), GlobShape::Prefix);
    assert_eq!(classify_glob("Foo*?"), GlobShape::Prefix);
}

#[test]
fn classify_glob_suffix() {
    assert_eq!(classify_glob("*List"), GlobShape::Suffix);
    assert_eq!(classify_glob("*.collect"), GlobShape::Suffix);
    assert_eq!(classify_glob("?Foo"), GlobShape::Suffix);
    assert_eq!(classify_glob("*"), GlobShape::Suffix);
    assert_eq!(classify_glob("*?Foo"), GlobShape::Suffix);
}

#[test]
fn classify_glob_mixed() {
    assert_eq!(classify_glob("*Foo*"), GlobShape::Mixed);
    assert_eq!(classify_glob("F*o"), GlobShape::Mixed);
    assert_eq!(classify_glob("*Foo?"), GlobShape::Mixed);
    assert_eq!(classify_glob("F*o*"), GlobShape::Mixed);
}

#[test]
fn reverse_str_basic() {
    assert_eq!(reverse_str("ImmutableList"), "tsiLelbatummI");
    assert_eq!(
        reverse_str("com.google.common.collect"),
        "tcelloc.nommoc.elgoog.moc"
    );
    assert_eq!(reverse_str(""), "");
    assert_eq!(reverse_str("A"), "A");
}

// ---------------------------------------------------------------------------
// Error case tests (no JDK required)
// ---------------------------------------------------------------------------

#[test]
fn search_without_index() {
    let temp = tempfile::tempdir().unwrap();
    let project_dir = temp.path().join("project");
    std::fs::create_dir_all(&project_dir).unwrap();

    let result = cli::search::run(
        &project_dir,
        &SearchQuery {
            query: Some("Foo"),
            symbol_types: &[],
            limit: 10,
            dependency: None,
            access_levels: &[],
            offset: 0,
            classpath: None,
            package: None,
        },
    );
    assert!(result.is_err(), "search without index should fail");

    let err = result.unwrap_err();
    let cli_err = err.downcast_ref::<CliError>().unwrap();
    assert_eq!(cli_err.exit_code, 3);
    assert_eq!(cli_err.error_code, "INDEX_NOT_FOUND");
}

#[test]
fn refresh_invalid_project() {
    let temp = tempfile::tempdir().unwrap();
    let project_dir = temp.path().join("nonexistent");

    let configs = vec!["compileClasspath".to_string()];
    let result = cli::refresh::run_with_java_home(&project_dir, &configs, true, None, 300);
    assert!(
        result.is_err(),
        "refresh on non-existent project should fail"
    );
}

#[test]
fn agentic_error_output() {
    let temp = tempfile::tempdir().unwrap();
    let project_dir = temp.path().join("project");
    std::fs::create_dir_all(&project_dir).unwrap();

    let result = cli::search::run(
        &project_dir,
        &SearchQuery {
            query: Some("Foo"),
            symbol_types: &[],
            limit: 10,
            dependency: None,
            access_levels: &[],
            offset: 0,
            classpath: None,
            package: None,
        },
    );
    let err = result.unwrap_err();
    let cli_err = err.downcast_ref::<CliError>().unwrap();

    assert_eq!(cli_err.error_code, "INDEX_NOT_FOUND");
    assert!(!cli_err.retryable);
    assert!(
        cli_err.suggested_command.is_some(),
        "INDEX_NOT_FOUND should have a suggested_command"
    );
    assert_eq!(
        cli_err.suggested_command.as_deref(),
        Some("classpath-surfer index refresh"),
        "suggested_command should be 'classpath-surfer index refresh'"
    );
}

#[test]
fn agentic_exit_codes() {
    let temp = tempfile::tempdir().unwrap();
    let project_dir = temp.path().join("project");
    std::fs::create_dir_all(&project_dir).unwrap();

    let result = cli::search::run(
        &project_dir,
        &SearchQuery {
            query: Some("Foo"),
            symbol_types: &[],
            limit: 10,
            dependency: None,
            access_levels: &[],
            offset: 0,
            classpath: None,
            package: None,
        },
    );
    let err = result.unwrap_err();
    let cli_err = err.downcast_ref::<CliError>().unwrap();
    assert_eq!(
        cli_err.exit_code, 3,
        "INDEX_NOT_FOUND should have exit code 3"
    );
    assert_eq!(cli_err.error_code, "INDEX_NOT_FOUND");
}

// ---------------------------------------------------------------------------
// Scope feature tests
// ---------------------------------------------------------------------------

#[test]
fn manifest_classpaths_by_gav() {
    use classpath_surfer::manifest::{
        ClasspathManifest, ConfigurationManifest, DependencyInfo, ModuleManifest,
    };
    use std::collections::BTreeSet;

    let make_dep = |group: &str, artifact: &str, version: &str, classpath: &str| DependencyInfo {
        group: group.to_string(),
        artifact: artifact.to_string(),
        version: version.to_string(),
        jar_path: PathBuf::from("/fake.jar"),
        source_jar_path: None,
        classpath: classpath.to_string(),
    };

    let manifest = ClasspathManifest {
        gradle_version: "8.14".to_string(),
        extraction_timestamp: "2024-01-01".to_string(),
        modules: vec![ModuleManifest {
            module_path: ":app".to_string(),
            configurations: vec![
                ConfigurationManifest {
                    name: "compileClasspath".to_string(),
                    dependencies: vec![
                        make_dep(
                            "com.google.guava",
                            "guava",
                            "33.4.0-jre",
                            "compileClasspath",
                        ),
                        make_dep("com.google.code.gson", "gson", "2.11.0", "compileClasspath"),
                    ],
                },
                ConfigurationManifest {
                    name: "runtimeClasspath".to_string(),
                    dependencies: vec![
                        make_dep(
                            "com.google.guava",
                            "guava",
                            "33.4.0-jre",
                            "runtimeClasspath",
                        ),
                        make_dep("org.slf4j", "slf4j-api", "2.0.0", "runtimeClasspath"),
                    ],
                },
            ],
        }],
    };

    let classpath_map = manifest.classpaths_by_gav();

    // guava appears in both
    let guava_classpaths = classpath_map
        .get("com.google.guava:guava:33.4.0-jre")
        .unwrap();
    assert_eq!(
        *guava_classpaths,
        BTreeSet::from(["compile".to_string(), "runtime".to_string()])
    );

    // gson is compile-only
    let gson_classpaths = classpath_map
        .get("com.google.code.gson:gson:2.11.0")
        .unwrap();
    assert_eq!(*gson_classpaths, BTreeSet::from(["compile".to_string()]));

    // slf4j is runtime-only
    let slf4j_classpaths = classpath_map.get("org.slf4j:slf4j-api:2.0.0").unwrap();
    assert_eq!(*slf4j_classpaths, BTreeSet::from(["runtime".to_string()]));
}

#[test]
fn search_result_classpaths_serialization() {
    use classpath_surfer::model::{SearchResult, SignatureDisplay, SymbolKind};

    let result = SearchResult {
        gav: "com.google.guava:guava:33.4.0-jre".to_string(),
        symbol_kind: SymbolKind::Class,
        fqn: "com.google.common.collect.ImmutableList".to_string(),
        simple_name: "ImmutableList".to_string(),
        signature: SignatureDisplay {
            java: "public abstract class ImmutableList<E>".to_string(),
            kotlin: None,
        },
        access_flags: "public abstract".to_string(),
        source: "source_jar".to_string(),
        source_language: None,
        classpaths: vec!["compile".to_string(), "runtime".to_string()],
    };

    let json = serde_json::to_value(&result).unwrap();
    let classpaths = json["classpaths"].as_array().unwrap();
    assert_eq!(classpaths.len(), 2);
    assert_eq!(classpaths[0], "compile");
    assert_eq!(classpaths[1], "runtime");
}

#[test]
fn overflow_indicator_viewport_overflow() {
    use ratatui::prelude::*;
    use ratatui::widgets::{Block, Borders, Cell, Row, Table, TableState};

    // 30 rows in a 12-high area → inner height 10 → viewport overflow
    let area = Rect::new(0, 0, 40, 12);
    let inner = area.inner(Margin::new(1, 1));
    assert_eq!(inner.height, 10);

    let rows: Vec<Row> = (0..30)
        .map(|i| Row::new(vec![Cell::from(format!("row {i}"))]))
        .collect();
    let table = Table::new(rows, [Constraint::Fill(1)])
        .block(Block::default().borders(Borders::ALL))
        .highlight_symbol(">> ");

    let mut state = TableState::default().with_selected(Some(0));
    let mut buf = Buffer::empty(area);
    ratatui::widgets::StatefulWidget::render(&table, area, &mut buf, &mut state);

    assert_eq!(state.offset(), 0);
    assert!(30 > state.offset() + inner.height as usize);
}

#[test]
fn overflow_indicator_has_more_below() {
    use ratatui::prelude::*;
    use ratatui::widgets::{Block, Borders, Cell, Clear, Row, Table, TableState};

    // 5 loaded rows in a 12-high area → all fit, but has_more_below = true
    let area = Rect::new(0, 0, 40, 12);
    let inner = area.inner(Margin::new(1, 1));
    assert_eq!(inner.height, 10);

    let rows: Vec<Row> = (0..5)
        .map(|i| Row::new(vec![Cell::from(format!("row {i}"))]))
        .collect();
    let table = Table::new(rows, [Constraint::Fill(1)])
        .block(Block::default().borders(Borders::ALL))
        .highlight_symbol(">> ");

    let mut state = TableState::default().with_selected(Some(0));
    let mut buf = Buffer::empty(area);
    ratatui::widgets::StatefulWidget::render(&table, area, &mut buf, &mut state);

    // Viewport doesn't overflow
    assert!(5 <= state.offset() + inner.height as usize);

    // Simulate render_overflow_indicators with has_more_below=true
    let offset = state.offset();
    let total_rows = 5usize;
    let visible_height = inner.height as usize;
    let viewport_overflow = total_rows > offset + visible_height;
    assert!(!viewport_overflow);

    // has_more_below path: "..." at row right after last item
    let items_shown = total_rows.saturating_sub(offset);
    let y = inner.y + items_shown as u16;
    assert!(
        y < inner.y + inner.height,
        "... should be within the inner area"
    );

    // Render the indicator and verify it appears in the buffer
    let dim = Style::default().fg(Color::DarkGray);
    let rect = Rect::new(inner.x, y, inner.width, 1);
    Clear.render(rect, &mut buf);
    Line::from("   ...").style(dim).render(rect, &mut buf);

    // Check the "..." text is at the expected position
    let cell = &buf[(inner.x + 3, y)];
    assert_eq!(cell.symbol(), ".");
}

#[test]
fn suffix_glob_reversed_regex_construction() {
    use classpath_surfer::model::glob_to_tantivy_regex;

    // Simulate the reverse_suffix_to_regex algorithm for simple_name (lowercase=true)
    // *List → strip "*" → "List" → lowercase → "list" → reverse → "tsil" → append "*" → "tsil*"
    let regex = glob_to_tantivy_regex("tsil*");
    assert!(regex::Regex::new(&regex).unwrap().is_match("tsilelbatummi"));
    assert!(!regex::Regex::new(&regex).unwrap().is_match("xyzabc"));

    // Simulate for package (lowercase=false)
    // *.collect → strip "*" → ".collect" → reverse → "tcelloc." → append "*" → "tcelloc.*"
    let regex = glob_to_tantivy_regex("tcelloc.*");
    assert!(
        regex::Regex::new(&regex)
            .unwrap()
            .is_match("tcelloc.nommoc.elgoog.moc")
    );
    assert!(!regex::Regex::new(&regex).unwrap().is_match("gnirts.modnar"));
}

#[test]
fn packages_for_dependency_without_symbols() {
    use classpath_surfer::index::{reader::IndexReader, schema::build_schema};
    let dir = tempfile::tempdir().unwrap();
    tantivy::Index::create_in_dir(dir.path(), build_schema()).unwrap();
    let reader = IndexReader::open(dir.path()).unwrap();
    let gav = "example:empty:1";
    for (packages, gavs) in [
        reader.list_packages_for_dependency(gav).unwrap(),
        reader.list_packages_for_gavs(&[gav]).unwrap(),
    ] {
        assert!(packages.is_empty());
        assert_eq!(gavs, [gav]);
    }
}

#[test]
fn classpath_filter_precedes_pagination() {
    use classpath_surfer::index::{reader::IndexReader, schema::build_schema};
    let dir = tempfile::tempdir().unwrap();
    let schema = build_schema();
    let index = tantivy::Index::create_in_dir(dir.path(), schema.clone()).unwrap();
    let mut writer = index
        .writer_with_num_threads::<tantivy::TantivyDocument>(1, 20_000_000)
        .unwrap();
    for cp in ["runtime", "compile,runtime"] {
        writer
            .add_document(tantivy::doc!(
                schema.get_field("fqn").unwrap() => "example.foo.Bar",
                schema.get_field("classpaths").unwrap() => cp
            ))
            .unwrap();
    }
    writer.commit().unwrap();
    let reader = IndexReader::open(dir.path()).unwrap();
    let mut sq = SearchQuery::with_types("example.foo.Bar", &[]);
    sq.classpath = Some("compile");
    for query in [Some("example.foo.Bar"), None] {
        sq.query = query;
        sq.limit = 1;
        let (rows, total, _) = reader.search(&sq).unwrap();
        assert_eq!((rows.len(), total), (1, 1));
        sq.limit = 0;
        let (rows, total, _) = reader.search(&sq).unwrap();
        assert_eq!((rows.len(), total), (0, 1));
    }
    sq.limit = 1;
    sq.classpath = Some("test");
    assert_eq!(reader.search(&sq).unwrap().1, 0);
}

#[test]
fn deleted_dependency_is_absent_from_browse_lists() {
    use classpath_surfer::index::{reader::IndexReader, schema::build_schema};
    use classpath_surfer::tui::search::{self, BrowserConfig, ColumnFocus};
    let dir = tempfile::tempdir().unwrap();
    let index_dir = dir.path().join(".classpath-surfer/index");
    std::fs::create_dir_all(&index_dir).unwrap();
    let schema = build_schema();
    let index = tantivy::Index::create_in_dir(&index_dir, schema.clone()).unwrap();
    let gav = schema.get_field("gav").unwrap();
    let package = schema.get_field("package").unwrap();
    let mut writer = index
        .writer_with_num_threads::<tantivy::TantivyDocument>(1, 20_000_000)
        .unwrap();
    for name in ["removed", "kept"] {
        writer
            .add_document(tantivy::doc!(gav => name, package => name))
            .unwrap();
    }
    writer.commit().unwrap();
    writer.delete_term(tantivy::Term::from_field_text(gav, "removed"));
    writer.commit().unwrap();
    // Issue #1: run the actual browser filter against an unmerged deletion.
    // No matches exits before entering raw terminal mode.
    search::run(
        dir.path(),
        &BrowserConfig {
            initial_focus: ColumnFocus::Pkg,
            pkg_query: Some("removed"),
            ..Default::default()
        },
    )
    .unwrap();
    let reader = IndexReader::open(&index_dir).unwrap();
    let expected = vec![("kept".to_string(), 1)];
    assert_eq!(reader.list_gavs().unwrap(), expected);
    assert_eq!(reader.list_packages().unwrap(), expected);
}
