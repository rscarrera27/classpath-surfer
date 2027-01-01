mod common;

use std::path::Path;

use common::require_indexed_project;

#[test]
fn find_json_output() {
    let project = require_indexed_project!();
    let output = common::cli_cmd(&project.project_dir)
        .args(["find", "ImmutableList", "--kind", "class", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["query"], "ImmutableList");
    assert!(json["total_matches"].as_u64().unwrap() > 0);
    assert!(json["results"][0]["jar"].is_string());
    assert!(json["results"][0].get("classpaths").is_none());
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
fn find_text_has_fqn_and_gav_first() {
    let project = require_indexed_project!();
    let output = common::cli_cmd(&project.project_dir)
        .args(["find", "ImmutableList", "--kind", "class", "--limit", "1"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let columns: Vec<_> = stdout.trim_end().split('\t').collect();
    assert_eq!(columns.len(), 4, "{stdout}");
    assert!(columns[0].ends_with("ImmutableList"));
    assert!(columns[1].contains(":guava:"));
    assert_eq!(columns[2], "class");
}

#[test]
fn empty_find_and_deps_are_quiet_successes() {
    let project = require_indexed_project!();
    for args in [
        &["find", "XyzNonExistentClassName12345"][..],
        &["deps", "XyzNonExistentDependency12345"][..],
    ] {
        let output = common::cli_cmd(&project.project_dir)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}");
        assert!(
            output.stdout.is_empty(),
            "{args:?}: stdout must contain no message"
        );
        assert!(
            !output.stderr.is_empty(),
            "{args:?}: diagnostic belongs on stderr"
        );
    }
}

#[test]
fn exact_classpath_is_reported_and_unknown_values_list_valid_ones() {
    let project = require_indexed_project!();
    let output = common::cli_cmd(&project.project_dir)
        .args([
            "find",
            "Gson",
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
    assert_eq!(json["classpath"], ":app:compileClasspath");

    let output = common::cli_cmd(&project.project_dir)
        .args(["deps", "--classpath", ":app:notAConfiguration"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Valid classpaths"));
    assert!(stderr.contains(":app:compileClasspath"));
}

#[test]
fn deps_text_is_one_gav_per_line_and_supports_substrings() {
    let project = require_indexed_project!();
    let output = common::cli_cmd(&project.project_dir)
        .args(["deps", "gson", "--limit", "10"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.lines().any(|line| line.contains(":gson:")));
    assert!(stdout.lines().all(|line| !line.contains('\t')));
}

#[test]
fn zero_limit_reports_truncation_when_results_exist() {
    let project = require_indexed_project!();
    for args in [["find", "Gson"], ["deps", "gson"]] {
        let output = common::cli_cmd(&project.project_dir)
            .args(args)
            .args(["--limit", "0"])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains("showing 0"));
    }
}

#[test]
fn removed_commands_and_options_are_rejected() {
    let project = require_indexed_project!();
    for args in [
        &["search", "symbol", "Gson"][..],
        &["index", "refresh"][..],
        &["find", "Gson", "--agentic"][..],
        &["find", "Gson", "--type", "class"][..],
        &["find", "Gson", "--package", "com.google.gson"][..],
        &["show", "com.google.gson.Gson", "--full"][..],
    ] {
        let output = common::cli_cmd(&project.project_dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn show_honors_explicit_lines_in_json() {
    let project = require_indexed_project!();
    let output = common::cli_cmd(&project.project_dir)
        .args([
            "show",
            "com.google.gson.Gson.fromJson",
            "--lines",
            "1:5",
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
    assert_eq!(json["fqn"], "com.google.gson.Gson.fromJson");
    assert_eq!(json["primary"]["line_count"], 5);
    assert!(
        json["primary"]["source_path"]
            .as_str()
            .unwrap()
            .ends_with("#L1-L5")
    );
    assert!(json["primary"].get("focus").is_none());
}

#[test]
fn show_class_is_bounded_by_default() {
    let project = require_indexed_project!();
    let output = common::cli_cmd(&project.project_dir)
        .args(["show", "com.google.gson.Gson", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(json["primary"]["line_count"].as_u64().unwrap() <= 200);
    assert!(json["jar"].is_string());
}

#[test]
fn invalid_line_ranges_are_usage_errors() {
    let project = require_indexed_project!();
    for range in ["0:2", "4:2", "1", "a:2"] {
        let output = common::cli_cmd(&project.project_dir)
            .args(["show", "com.google.gson.Gson", "--lines", range])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{range}");
    }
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
        ["find", "Gson"],
        ["show", "com.google.gson.Gson"],
        ["deps", "gson"],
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
    let deps = || {
        common::cli_cmd(&project)
            .args(["deps", "--json"])
            .output()
            .unwrap()
    };
    assert!(deps().stderr.is_empty());
    let mut config = classpath_surfer::config::Config::load(&project).unwrap();
    config.configurations = vec!["compileClasspath".into()];
    config.save(&project).unwrap();
    let membership = sync("yes");
    assert_eq!(membership["mode"], "incremental");
    assert_eq!(membership["artifacts_processed"], 0);
    let dir = project.join(".classpath-surfer");
    std::fs::write(dir.join("sync-hints.json"), "{").unwrap();
    let output = deps();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Cannot check index freshness"));
    let manifest = dir.join("manifest.json");
    std::fs::write(&manifest, r#"{"artifacts":[],"classpaths":{":bad":[1]}}"#).unwrap();
    for code in ["INVALID_MANIFEST", "INDEX_NOT_FOUND"] {
        if code == "INDEX_NOT_FOUND" {
            std::fs::remove_file(&manifest).unwrap();
        }
        let output = deps();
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
