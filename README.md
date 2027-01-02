<div align="center">

# classpath-surfer

**Fast dependency symbol search for Gradle Java/Kotlin projects**

[![CI](https://github.com/rscarrera27/classpath-surfer/actions/workflows/ci.yml/badge.svg)](https://github.com/rscarrera27/classpath-surfer/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.94%2B-orange.svg)](https://www.rust-lang.org/)

Index classes, methods, and fields from your resolved classpaths once,<br>
then search locally and read source from the CLI or [Claude Code](https://claude.ai/claude-code).

[English](README.md) | [한국어](README_ko.md)

</div>

> [!WARNING]
> This project is in **alpha**. APIs, CLI flags, index formats, and configuration schemas may change without backward compatibility. Bug reports and feedback are welcome.

---

## Why

Which version of a library does `:app:runtimeClasspath` use? Where is a method declared? A Gradle cache can contain many versions of the same JAR, and different modules can resolve different versions.

**classpath-surfer** uses [Tantivy](https://github.com/quickwit-oss/tantivy) to index the JARs Gradle resolves for each project and configuration. Search by symbol name, narrow the results to a classpath, and open the matching source. Both lookups run locally without starting Gradle.

The three-command CLI is designed for coding agents and automation. It returns compact text by default and structured JSON with `--json`.

## Quick Start

> [!NOTE]
> Pre-built binaries are currently available for **Apple Silicon (aarch64) only**. For other platforms or building from source, see [CONTRIBUTING.md](CONTRIBUTING.md).

```bash
brew install rscarrera27/tap/classpath-surfer
```

Homebrew also installs the shorter `cpsurf` alias. The examples below assume a Gradle project with an `:app` module that uses Gson.

```bash
cd your-gradle-project
classpath-surfer sync
classpath-surfer find '*.Gson#fromJson' --classpath :app:runtimeClasspath
classpath-surfer show com.google.code.gson:gson:2.11.0 'com.google.gson.Gson#fromJson(java.lang.String,java.lang.Class)'
```

Run `sync` to build the index. Pick the GAV and symbol from a `find` row, then pass them to `show`. Use the version resolved in your project and quote the symbol including its parentheses.

## CLI

```text
classpath-surfer find [FQN_GLOB]      [--classpath] [--dependency] [--kind] [--access] [--limit]
classpath-surfer show <GAV> <FQN_OR_SYMBOL> [--classpath] [--lines START:END]
classpath-surfer sync                 [--rebuild]

Global:                               [--project-dir] [--json]
```

Use `--project-dir <PATH>` to select a Gradle root. All `find` filters combine with AND. Pass the exact Gradle project path and configuration to `--classpath` or omit it to search all collected classpaths.

### Find symbols with `find`

Match the entire fully qualified name (FQN) without parameters. Use `package.Class` or `package.Class#member`. Matching is case-sensitive. A quoted `*` matches zero or more characters and `?` matches one, including `.` and `#`. Omit the pattern to list all symbols that pass the filters.

```bash
classpath-surfer find '*.Gson#fromJson'
classpath-surfer find "com.google.common.collect.Immutable*" --kind class
classpath-surfer find '*#launch' --kind method --dependency 'org.jetbrains.kotlinx:*'
classpath-surfer find --dependency "com.google.guava:guava:*" --access all --limit 10
```

- `--kind` accepts `class`, `method`, and `field`. Separate multiple values with commas.
- `--access` defaults to `public`. Use `protected`, `package-private`, `private`, a comma-separated list, or `all`.
- `--dependency` accepts a GAV or glob.
- Each symbol occupies one headerless TSV row. A symbol from the same JAR counts once across classpaths. The default `--limit` is 20 symbols.
- The eight columns in order are `gav`, `symbol`, `kind`, `signature`, `classpaths`, `jar`, `source_jar`, `source_path`. Column 5 is comma-separated. Columns 7 and 8 stay empty when no source JAR is available.
- `--json` returns `total_matches`, `has_more` and a flat `results` array. Each result has a `classpaths` array and omits unavailable source paths.

Use a tab separator with `awk` to preserve spaces in signatures and paths. The first example selects method coordinates and symbols. The second selects source JARs and their internal file paths.

```bash
classpath-surfer find '*.Gson#*' | awk -F '\t' '$3 == "method" {print $1, $2}'
classpath-surfer find '*.Gson' --kind class | awk -F '\t' '$7 != "" && $8 != "" {print $7, $8}'
```

### Read source with `show`

Pass the first two `find` columns in order, quoting the symbol. Omit parameter types only when the name is unique. Optionally use `--classpath` to target a module or distinguish JARs sharing a GAV. Multiple matches return `AMBIGUOUS_SYMBOL` with available candidate commands in `suggested_commands` for JSON.

- Use erased JVM parameter types such as `(java.lang.String,int[])`, or `()` for no arguments. Write nested classes as `Outer$Inner` and constructors as `Gson#Gson()`.
- If a field and method share a name or methods differ only in return type, append a JVM descriptor as in `a.B#value:I` or `a.B#value:()I`.

```bash
classpath-surfer show com.google.code.gson:gson:2.11.0 'com.google.gson.Gson#newBuilder'
classpath-surfer show com.google.code.gson:gson:2.11.0 'com.google.gson.Gson#fromJson(java.lang.String,java.lang.Class)'
classpath-surfer show com.google.code.gson:gson:2.11.0 com.google.gson.Gson --classpath :app:runtimeClasspath --lines 201:400
```

Text stdout contains plain code without line numbers. Source origin and range go to stderr. JSON includes top-level `content`, `source` and `language`. Excerpts include `start_line`, `end_line` and `total_lines`. The optional `symbol_line` is an estimate.

By default, read up to 200 lines from a class declaration or 25 lines on each side of a member. Decompiled output and files with no known position default to the whole file. Use `--lines START:END` for an inclusive, one-based range in either source or decompiled code.

### Refresh the index with `sync`

Run `classpath-surfer sync` after dependency changes or whenever a result looks outdated. Every sync runs Gradle. It reindexes new and changed JARs, removes obsolete symbols, and updates classpath membership. Use `sync --rebuild` to force a full rebuild.

| Signal | What to do |
|---|---|
| `The index may be stale` on stderr | The lookup still uses the last synced index. Sync if you need current results. A missing warning cannot guarantee freshness. |
| Missing or incompatible index or manifest | Run `sync` and retry. Older index formats rebuild automatically. |
| Unknown classpath | Choose one of the listed project/configuration pairs. |
| Resolution failure | Inspect stderr or JSON `failures` even after exit 0. Fix the Gradle issue and sync again. Queries that include failed classpaths return an error. |

**Upgrading to index format 4** — Run `sync` once to rebuild older indexes. Your configuration is preserved.

### JSON and automation

Use `--json` for structured results and error details.

```bash
classpath-surfer --json find '*.Gson' --kind class --classpath :app:runtimeClasspath --limit 20
classpath-surfer --json show com.google.code.gson:gson:2.11.0 com.google.gson.Gson
```

Only data goes to stdout. Diagnostics, match-count summaries, and truncation notices go to stderr. Result ordering is stable, and closing a pipe early does not cause a broken-pipe panic. Only terminal diagnostics use color. Set `NO_COLOR` to disable it. Unknown classpath errors include `valid_classpaths` in JSON.

| Exit code | Meaning |
|-----------|---------|
| 0 | Success. An empty `find` also returns 0 |
| 1 | General failure |
| 2 | Usage error, such as invalid arguments |
| 3 | Missing resource, incompatible index, or no match for `show` |

In JSON mode, `sync` reports `full`, `incremental`, or `up_to_date`. The last value means Gradle ran and the manifest stayed the same. A classpath-only update can report `incremental` with zero JARs processed.

## Claude Code Integration

```bash
# Inside Claude Code
/plugin marketplace add https://github.com/rscarrera27/classpath-surfer
/plugin install classpath-surfer
```

After installing the CLI and plugin, use the `/classpath-surfer` skill in [Claude Code](https://claude.ai/claude-code).

```text
/classpath-surfer find '*.Gson' --kind class --classpath :app:runtimeClasspath
/classpath-surfer show com.google.code.gson:gson:2.11.0 com.google.gson.Gson
/classpath-surfer sync
```

After dependency edits, the coding agent runs `classpath-surfer sync` once per affected build before the next lookup or handoff. If a branch switch, an unexpected version, or a missing API raises doubts about the index, the agent can sync and retry even without a warning.

## Configuration

`sync` creates `.classpath-surfer/config.json` if it is missing and preserves existing settings:

```json
{
  "decompiler": "cfr",
  "decompiler_jar": null,
  "configurations": ["compileClasspath", "runtimeClasspath"],
  "sync_hint_paths": [
    "**/*.gradle",
    "**/*.gradle.kts",
    "**/gradle.properties",
    "**/gradle.lockfile",
    "**/gradle/libs.versions.toml",
    "**/gradle/wrapper/gradle-wrapper.properties",
    "**/buildSrc/src/**",
    "**/build-logic/src/**"
  ],
  "no_decompile": false,
  "gradle_timeout": null
}
```

| Field | Description |
|-------|-------------|
| `decompiler` | `"cfr"` or `"vineflower"` |
| `decompiler_jar` | Explicit path to the decompiler JAR. If unset, reads `CFR_JAR` or `VINEFLOWER_JAR` |
| `configurations` | Gradle configuration names to collect for each project |
| `sync_hint_paths` | File paths or globs used for freshness warnings. Omit for the defaults above, supply a list to replace them, or use `[]` to disable file checks. |
| `no_decompile` | Default `false`. When `true`, fail instead of decompiling if no source JAR is available |
| `gradle_timeout` | Gradle execution timeout in seconds. Default: 300 (5 minutes) |

Patterns are relative to the project root and also apply to external Gradle project roots. Recursive scans skip `.git`, `.gradle`, `.classpath-surfer`, and `build` directories. For local JARs, add `libs/**/*.jar` to the list. For other version catalogs, add their paths, for example `gradle/custom.toml`.

Queries compare file names, sizes, and modification times with the last sync. Changes to `configurations` or the pattern list also produce a warning. A warning never starts Gradle. Run `sync` after editing the list to establish a new baseline.

## How It Works

```mermaid
graph TD
    A["sync\nGradle init script"] --> B[".classpath-surfer/manifest.json"]
    B --> B1["artifacts: JAR + source JAR"]
    B --> B2["classpaths: exact project/configuration"]
    B --> B3["failures: resolution errors"]
    B1 --> C["cafebabe .class parsing\n+ Kotlin metadata"]
    C --> D["Tantivy symbol index\nFQN · descriptor · kind · signature · JAR"]
    B2 --> E["classpath-aware filtering"]
    D --> E
    E --> F1["find"]
    E --> F2["show\nsource JAR or decompiler"]
```

The exporter disables Gradle's configuration cache and Isolated Projects only for the extraction command. Normal builds keep their existing settings. The init script lives in `.classpath-surfer/` and loads only during export.


`show` reads a single source JAR entry using its indexed path. Cached decompiled code is validated against the class bytes and decompiler JAR contents. Sync prunes entries for changed and removed JARs. A full rebuild clears the cache.
## Requirements

- **Gradle 7.x, 8.x, and 9.x** JVM projects are supported. The CLI uses the project's `gradlew` when available and falls back to `gradle` on `PATH`.
- Indexing requires a [JDK compatible with your Gradle version](https://docs.gradle.org/current/userguide/compatibility.html). Decompilation via `show` also uses Java.

### Compatibility tests

| Gradle | JDKs tested | Coverage |
|---|---|---|
| 7.0 | 11 | Composite builds and incremental synchronization |
| 7.6.4 | 17 | Java and Kotlin dependencies |
| 8.0 | 17 | Composite builds and incremental synchronization |
| 8.5, 8.14 | 17, 21 | Java and Kotlin dependencies |
| 8.14, 9.9.4 | 21 | Composite builds and incremental synchronization |

[Spring Boot 4](https://docs.spring.io/spring-boot/system-requirements.html) requires Java 17 or later and Gradle 8.x (8.14 or later) or 9.x. The following Kotlin DSL builds use the Boot plugin and its dependency BOM to index Spring MVC and a runtime-only H2 driver.

| JDK | Gradle | Spring Boot |
|---|---|---|
| 21 | 8.14 | 4.0.11 |
| 17 | 9.0.0 | 4.0.11 |
| 21 | 9.9.4 | 4.2.1 |

## Contributing

Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for details.

## License

Licensed under the [Apache License, Version 2.0](LICENSE).

---

<div align="center">
<sub>Designed by a human. Built by <a href="https://claude.ai/claude-code">Claude Code</a>.</sub>
</div>
