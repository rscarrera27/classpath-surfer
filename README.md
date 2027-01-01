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

**classpath-surfer** uses [Tantivy](https://github.com/quickwit-oss/tantivy) to index the JARs Gradle resolves for each project and configuration. Search by symbol name, narrow the results to a classpath, and open the matching source. All three lookups run locally without starting Gradle.

The four-command CLI is designed for coding agents and automation. It returns compact text by default and structured JSON with `--json`.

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
classpath-surfer deps gson --classpath :app:runtimeClasspath
classpath-surfer find Gson --kind class --classpath :app:runtimeClasspath
classpath-surfer show com.google.gson.Gson.fromJson --classpath :app:runtimeClasspath
```

`sync` resolves dependencies and creates a local index. The next three commands identify the resolved version, find the class, and open the method source. Replace `:app:runtimeClasspath` with your project's classpath or omit the filter to search across modules.

## CLI

```text
classpath-surfer find [NAME]   [--classpath] [--dependency] [--kind] [--access] [--limit]
classpath-surfer show <FQN>    [--classpath] [--dependency] [--lines <START:END>]
classpath-surfer deps [NAME]   [--classpath] [--limit]
classpath-surfer sync          [--rebuild]

Global:                        [--project-dir] [--json]
```

Use `--project-dir <PATH>` to select a Gradle root. All filters combine with AND. A classpath is a Gradle project path plus a configuration name, such as `:app:compileClasspath`. Without `--classpath`, lookups span every collected classpath, so a symbol may appear in several versions.

### Check versions with `deps`

Each line gives the group, artifact, and version (GAV) of a resolved module, or a local file identifier. Match a substring or a quoted glob. Both `deps` and `find` return up to 20 results by default.

```bash
classpath-surfer deps gson
classpath-surfer deps "io.netty:*" --classpath :app:runtimeClasspath --limit 50
```

### Find symbols with `find`

Search by name, CamelCase token, fully qualified name (FQN), or glob. Omit the name to browse the symbols in a dependency. The index covers JVM languages including Java, Kotlin, Scala, Groovy, and Clojure.

```bash
classpath-surfer find Immutable
classpath-surfer find "com.google.common.collect.Immutable*" --kind class
classpath-surfer find launch --kind method --dependency "org.jetbrains.kotlinx:*"
classpath-surfer find --dependency "com.google.guava:guava:*" --access all --limit 10
```

- `--kind` accepts `class`, `method`, and `field`. Separate multiple values with commas.
- `--access` defaults to `public`. Use `protected`, `package-private`, `private`, a comma-separated list, or `all`.
- Text columns are **FQN, GAV, kind, signature**, separated by tabs. JSON also exposes Kotlin signatures when decoded from `@kotlin.Metadata`.

### Read source with `show`

Pass the FQN from `find`. Use `--dependency` with the GAV to select a version. If multiple JARs match, `show` lists candidate commands. Narrow the query by dependency or exact classpath.

```bash
classpath-surfer show com.google.gson.Gson --dependency com.google.code.gson:gson:2.11.0
classpath-surfer show com.google.gson.Gson.fromJson
classpath-surfer show com.google.gson.Gson --lines 201:400
```

Classes start at the declaration and show up to 200 lines. Methods and fields include 25 lines on each side. `--lines START:END` uses inclusive, one-based source line numbers. If matching source is unavailable, `show` can decompile the class with CFR or Vineflower.

### Refresh the index with `sync`

Run `classpath-surfer sync` after dependency changes or whenever a result looks outdated. Every sync runs Gradle. It reindexes new and changed JARs, removes obsolete symbols, and updates classpath membership. Use `sync --rebuild` to force a full rebuild.

| Signal | What to do |
|---|---|
| `The index may be stale` on stderr | The lookup still uses the last synced index. Sync if you need current results. A missing warning cannot guarantee freshness. |
| Missing or incompatible index or manifest | Run `sync` and retry. Older index formats rebuild automatically. |
| Unknown classpath | Choose one of the listed project/configuration pairs. |
| Resolution failure | Inspect stderr or JSON `failures` even after exit 0. Fix the Gradle issue and sync again. Queries that include failed classpaths return an error. |

**Upgrading from 0.11.0** — Index format 3 is compatible. Run `sync` once to initialize file checks. Your existing configuration is preserved.

### JSON and automation

Use `--json` for structured results and error details.

```bash
classpath-surfer --json find Gson --classpath :app:runtimeClasspath --limit 20
classpath-surfer --json show com.google.gson.Gson --lines 1:200
classpath-surfer --project-dir /path/to/gradle-project --json deps gson
```

Only data goes to stdout. Diagnostics, match-count summaries, and truncation notices go to stderr. Result ordering is stable, and closing a pipe early does not cause a broken-pipe panic.

| Exit code | Meaning |
|-----------|---------|
| 0 | Success. `find` and `deps` also return 0 when they have no results |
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
/classpath-surfer find Gson --classpath :app:runtimeClasspath
/classpath-surfer show com.google.gson.Gson --lines 1:200
/classpath-surfer deps gson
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
    C --> D["Tantivy symbol index\nFQN · name · kind · signature · JAR"]
    B2 --> E["classpath-aware filtering"]
    D --> E
    E --> F1["find / deps"]
    E --> F2["show\nsource JAR or decompiler"]
```

The exporter disables Gradle's configuration cache and Isolated Projects only for the extraction command. Normal builds keep their existing settings. The init script lives in `.classpath-surfer/` and loads only during export.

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
