mod common;

use std::path::Path;

use common::require_indexed_project;
const CP: &str = ":app:compileClasspath";
const GAV: &str = "com.google.code.gson:gson:2.11.0";

#[test]
fn find_json_output() {
    let project = require_indexed_project!();
    let output = common::cli_cmd(&project.project_dir)
        .args(["find", "*.ImmutableList", "--kind", "class", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();

    assert!(json["total_matches"].as_u64().unwrap() > 0);
    assert!(json.get("artifacts").is_none());
    let symbol = &json["results"][0];
    assert!(symbol["jar"].as_str().unwrap().ends_with(".jar"));
    assert!(
        symbol["source_jar"]
            .as_str()
            .unwrap()
            .ends_with("-sources.jar")
    );

    assert_eq!(
        symbol["source_path"],
        "com/google/common/collect/ImmutableList.java"
    );
    assert_eq!(symbol["kind"], "class");
    assert!(symbol["signature"].is_string());
    assert!(symbol["classpaths"].is_array());
    assert!(symbol["gav"].as_str().unwrap().contains(":guava:"));
}

#[test]
fn json_error_format() {
    let output = common::cli_cmd(Path::new("/tmp/nonexistent-classpath-surfer-test"))
        .args(["find", "Foo", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["success"], false);
    assert_eq!(json["error_code"], "INVALID_PROJECT_DIR");
    assert!(json["error"].is_string());
}

#[test]
fn missing_index_suggests_sync_without_running_gradle() {
    let temp = tempfile::tempdir().unwrap();
    let output = common::cli_cmd(temp.path())
        .args(["find", "Foo"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("classpath-surfer sync"));
    assert!(!temp.path().join(".classpath-surfer").exists());
}

#[test]
fn find_text_includes_artifact_and_source_paths() {
    let project = require_indexed_project!();
    let output = common::cli_cmd(&project.project_dir)
        .args(["find", "*.ImmutableList", "--kind", "class", "--limit", "1"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1);
    let columns: Vec<_> = stdout.lines().next().unwrap().split('\t').collect();
    assert_eq!(columns.len(), 8);
    assert!(columns[0].contains(":guava:"));
    assert!(columns[1].ends_with("ImmutableList"));
    assert_eq!(columns[2], "class");
    assert_eq!(columns[4], ":app:compileClasspath,:app:runtimeClasspath");
    assert!(columns[5].ends_with(".jar"));
    assert!(columns[6].ends_with("-sources.jar"));
    assert_eq!(columns[7], "com/google/common/collect/ImmutableList.java");
}

#[test]
fn empty_find_is_a_success() {
    let project = require_indexed_project!();
    let output = common::cli_cmd(&project.project_dir)
        .args(["find", "XyzNonExistentClassName12345"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}

#[test]
fn exact_classpath_is_reported_and_unknown_values_list_valid_ones() {
    let project = require_indexed_project!();
    let output = common::cli_cmd(&project.project_dir)
        .args([
            "find",
            "*.Gson",
            "--classpath",
            ":app:compileClasspath",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["results"][0]["classpaths"], serde_json::json!([CP]));

    let output = common::cli_cmd(&project.project_dir)
        .args(["find", "--classpath", ":app:notAConfiguration"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Valid classpaths"));
    assert!(stderr.contains(":app:compileClasspath"));
}

#[test]
fn unknown_classpath_json_lists_choices_and_suggests_sync() {
    let project = require_indexed_project!();
    let output = common::cli_cmd(&project.project_dir)
        .args([
            "show",
            "--classpath",
            ":missing:compileClasspath",
            GAV,
            "com.google.gson.Gson",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        json["valid_classpaths"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!(CP))
    );
    assert_eq!(json["suggested_command"], "classpath-surfer sync");
}

#[test]
fn find_limit_counts_symbols_once_across_classpaths() {
    let project = require_indexed_project!();
    for limit in [0, 1, 2] {
        let output = common::cli_cmd(&project.project_dir)
            .args(["find", "*.Gson", "--limit", &limit.to_string(), "--json"])
            .output()
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(json["total_matches"], 1);
        assert_eq!(json["has_more"], limit == 0);
        if limit == 0 {
            assert_eq!(json["results"], serde_json::json!([]));
        } else {
            let a = &json["results"][0];
            assert_eq!(
                a["classpaths"],
                serde_json::json!([CP, ":app:runtimeClasspath"])
            );
            assert_eq!(json["results"].as_array().unwrap().len(), 1);
        }
    }
}

#[test]
fn removed_commands_and_options_are_rejected() {
    let project = require_indexed_project!();
    for args in [
        &["search", "symbol", "*.Gson"][..],
        &["index", "refresh"][..],
        &["find", "*.Gson", "--agentic"][..],
        &["find", "*.Gson", "--type", "class"][..],
        &["find", "*.Gson", "--package", "com.google.gson"][..],
        &["show", "com.google.gson.Gson", "--full"][..],
        &["deps"][..],
    ] {
        let output = common::cli_cmd(&project.project_dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn show_text_is_plain_and_json_is_flat() {
    let project = require_indexed_project!();
    let args = [
        "show",
        "--classpath",
        CP,
        GAV,
        "com.google.gson.Gson#newBuilder",
        "--lines",
        "408:410",
    ];
    let output = common::cli_cmd(&project.project_dir)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text.lines().count(), 3);
    assert!(text.starts_with("  public GsonBuilder newBuilder()"));
    assert!(!text.contains('|'));
    assert!(!output.stderr.contains(&27));
    let output = common::cli_cmd(&project.project_dir)
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["content"], text.trim_end());
    assert_eq!(json["start_line"], 408);
    assert_eq!(json["end_line"], 410);
    assert_eq!(json["source_path"], "com/google/gson/Gson.java");
    for key in [
        "primary",
        "symbol_name",
        "source_language",
        "jar",
        "focus",
        "line_count",
    ] {
        assert!(json.get(key).is_none(), "{key}");
    }
}

#[test]
fn show_rejects_invalid_ranges_and_gav_globs() {
    let project = require_indexed_project!();
    for range in ["0:1", "2:1", "1", "x:3", "99999:99999"] {
        let out = common::cli_cmd(&project.project_dir)
            .args(["show", GAV, "com.google.gson.Gson", "--lines", range])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{range}");
    }
    let out = common::cli_cmd(&project.project_dir)
        .args(["show", "g:*", "com.google.gson.Gson"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn sync_resolves_untracked_inputs_and_queries_warn_on_stale_snapshots() {
    let java = common::require_jdk!("21");
    let (_temp, project) = common::fresh_project("8.14");
    std::fs::write(project.join("settings.gradle"), "include ':app'").unwrap();
    std::fs::write(
        project.join("app/build.gradle"),
        r#"
        plugins { id 'java' }
        dependencies {
            if (System.getenv('SURFER_TEST_GSON') == 'yes') {
                implementation 'com.google.code.gson:gson:2.11.0'
            }
        }
    "#,
    )
    .unwrap();
    let sync = |flag: &str| {
        let output = common::cli_cmd(&project)
            .env("JAVA_HOME", &java)
            .env("SURFER_TEST_GSON", flag)
            .args(["sync", "--json"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("Resolving classpaths with Gradle")
        );
        let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(json["failures"].as_array().unwrap().is_empty());
        json
    };
    assert_eq!(sync("no")["mode"], "full");
    assert_eq!(sync("yes")["mode"], "incremental");
    let unchanged = sync("yes");
    assert_eq!(unchanged["mode"], "up_to_date");
    assert_eq!(unchanged["artifacts_processed"], 0);

    std::fs::write(project.join("gradle.properties"), "# changed").unwrap();
    for args in [
        &["find", "*.Gson"][..],
        &["show", GAV, "com.google.gson.Gson"][..],
    ] {
        for json in [true, false] {
            let mut cmd = common::cli_cmd(&project);
            cmd.args(args);
            if json {
                cmd.arg("--json");
            }
            let output = cmd.output().unwrap();
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(output.status.success(), "{args:?}: {stderr}");
            assert!(
                stderr.contains("warning: The index may be stale")
                    && stderr.contains("classpath-surfer sync")
            );
            assert!(!stderr.contains("Resolving classpaths"));
            assert!(String::from_utf8_lossy(&output.stdout).contains("gson"));
            if json {
                serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap();
            }
        }
    }
    assert_eq!(sync("yes")["mode"], "up_to_date");
    let lookup = || {
        common::cli_cmd(&project)
            .args(["find", "*.Gson", "--json"])
            .output()
            .unwrap()
    };
    assert!(lookup().stderr.is_empty());
    let mut config = classpath_surfer::config::Config::load(&project).unwrap();
    config.configurations = vec!["compileClasspath".into()];
    config.save(&project).unwrap();
    let membership = sync("yes");
    assert_eq!(membership["mode"], "incremental");
    assert_eq!(membership["artifacts_processed"], 0);
    let dir = project.join(".classpath-surfer");
    std::fs::write(dir.join("sync-hints.json"), "{").unwrap();
    let output = lookup();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Cannot check index freshness"));
    let manifest = dir.join("manifest.json");
    std::fs::write(&manifest, r#"{"artifacts":[],"classpaths":{":bad":[1]}}"#).unwrap();
    for code in ["INVALID_MANIFEST", "INDEX_NOT_FOUND"] {
        if code == "INDEX_NOT_FOUND" {
            std::fs::remove_file(&manifest).unwrap();
        }
        let output = lookup();
        assert_eq!(output.status.code(), Some(3));
        let error: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(error["error_code"], code);
        assert_eq!(error["suggested_command"], "classpath-surfer sync");
    }
}

#[cfg(unix)]
#[test]
fn sync_reports_failed_gradle_export() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let wrapper = temp.path().join("gradlew");
    std::fs::write(&wrapper, "#!/bin/sh\necho export-failed >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let output = common::cli_cmd(temp.path())
        .args(["sync"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("export-failed"));
    assert!(output.stdout.is_empty());
}

#[cfg(unix)]
#[test]
fn closed_pipe_exits_without_panic() {
    use std::process::Stdio;
    let project = require_indexed_project!();
    let mut child = common::cli_cmd(&project.project_dir)
        .args(["find", "--limit", "100000"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!String::from_utf8_lossy(&output.stderr).contains("panicked"));
}

#[test]
fn show_rejects_globs_before_opening_an_index() {
    let temp = tempfile::tempdir().unwrap();
    for pattern in ["*.Gson", "com.google.gson.Gson#*", "a.B#m(?)"] {
        let output = common::cli_cmd(temp.path())
            .args(["show", GAV, pattern, "--json"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let error: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(error["error_code"], "INVALID_SHOW_REFERENCE");
        assert!(
            error["error"]
                .as_str()
                .unwrap()
                .contains("classpath-surfer find")
        );
    }
}

#[test]
fn find_returns_exact_references_and_show_requires_one_symbol() {
    let project = require_indexed_project!();
    let run = |args: &[&str], expected| {
        let output = common::cli_cmd(&project.project_dir)
            .args(args)
            .args(if args[0] == "find" {
                &["--classpath", CP][..]
            } else {
                &[]
            })
            .arg("--json")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(expected), "{args:?} {output:?}");
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
    };
    let key = "com.google.gson.Gson#fromJson";
    let found = run(&["find", "*.Gson#fromJson"], 0);
    assert_eq!(found["total_matches"], 11);
    assert_eq!(run(&["find", key], 0)["results"], found["results"]);
    let error = run(&["show", GAV, key], 1);
    assert_eq!(error["error_code"], "AMBIGUOUS_SYMBOL");
    let message = error["error"].as_str().unwrap();
    assert!(message.contains("11 symbols match"), "{message}");
    let commands = error["suggested_commands"].as_array().unwrap();
    assert_eq!(commands.len(), 11);
    assert!(
        commands
            .iter()
            .all(|c| !c.as_str().unwrap().contains("--dependency"))
    );
    let mut windows = std::collections::BTreeSet::new();
    for result in found["results"].as_array().unwrap() {
        let reference = result["symbol"].as_str().unwrap();
        assert!(reference.starts_with("com.google.gson.Gson#fromJson("));
        assert!(
            commands
                .iter()
                .any(|c| c == &format!("classpath-surfer show {GAV} '{reference}'"))
        );
        let shown = run(&["show", GAV, reference], 0);
        assert_eq!(shown["symbol"], reference);
        windows.insert(shown["symbol_line"].as_u64().unwrap());
    }
    assert_eq!(windows.len(), 11);
    for name in [
        "Gson",
        "gson",
        "Gso",
        "Gson OR GsonBuilder",
        "*.gson",
        "com.google.gson.Gson.fromJson",
        "*.Gson#fromJson(*)",
    ] {
        assert_eq!(
            run(
                &["find", name, "--dependency", "com.google.code.gson:gson:*"],
                0
            )["total_matches"],
            0,
            "{name}"
        );
    }
    let unique = run(&["show", GAV, "com.google.gson.Gson#newBuilder"], 0);
    assert_eq!(unique["symbol"], "com.google.gson.Gson#newBuilder()");
    assert_eq!(
        run(&["show", GAV, "com.google.gson.Gson#Gson()"], 0)["symbol"],
        "com.google.gson.Gson#Gson()"
    );
    assert_eq!(
        run(&["show", GAV, "com.google.gson.Gson#fromJson(int)"], 3)["error_code"],
        "SYMBOL_NOT_FOUND"
    );
    assert_eq!(
        run(
            &[
                "find",
                "com.google.gson.internal.bind.TypeAdapters#STRING_*",
                "--kind",
                "field"
            ],
            0
        )["total_matches"],
        5
    );
    assert_eq!(
        run(&["find", "*.Gso?", "--kind", "class"], 0)["total_matches"],
        1
    );
    let output = common::cli_cmd(&project.project_dir)
        .args(["find", key, "--limit", "1"])
        .output()
        .unwrap();
    let line = String::from_utf8(output.stdout).unwrap();
    let mut columns = line.lines().next().unwrap().split('\t');
    let gav = columns.next().unwrap();
    let symbol = columns.next().unwrap();
    assert_eq!(run(&["show", gav, symbol], 0)["symbol"], symbol);
}
