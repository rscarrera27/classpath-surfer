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

## Features

| | Feature | Description |
|---|---------|-------------|
| :mag: | **Symbol search** | Find symbols by name, FQN, or glob; filter by kind, dependency, access level, and exact classpath |
| :dart: | **Classpath-accurate versions** | Select a Gradle project path and configuration such as `:app:runtimeClasspath`, rather than a build-wide `compile` or `runtime` label |
| :zap: | **Incremental synchronization** | Each `sync` resolves Gradle classpaths and reindexes only new or changed JARs |
| :globe_with_meridians: | **Kotlin signatures** | Decode `@kotlin.Metadata` protobuf to display native Kotlin signatures such as `suspend fun` and `data class` |
| :package: | **JVM-language agnostic** | Read symbols from dependencies written in Java, Kotlin, Scala, Groovy, Clojure, and other JVM languages |
| :page_facing_up: | **Bounded source lookup** | Read source JARs when available, otherwise decompile with CFR or Vineflower; class and member output is bounded by default |
| :robot: | **Agent-first output** | Stable, pipe-friendly text with data on stdout and diagnostics on stderr; optional JSON and classified exit codes |

## Quick Start

### Install

> [!NOTE]
> Pre-built binaries are currently available for **Apple Silicon (aarch64) only**. For other platforms or building from source, see [CONTRIBUTING.md](CONTRIBUTING.md).

```bash
brew install rscarrera27/tap/classpath-surfer
```

The binary is also installed as **`cpsurf`**, which can be used anywhere in place of `classpath-surfer`:

```bash
cpsurf find ImmutableList   # same as: classpath-surfer find ImmutableList
```

### Set up or update a project

```bash
cd your-gradle-project
classpath-surfer sync
```

Each `sync` runs Gradle, even if no tracked files have changed. It handles first-time setup, updates classpath membership, removes obsolete symbols, and indexes only new or changed JARs. The JSON mode `up_to_date` means Gradle ran and the resolved manifest was unchanged.

`find`, `show`, and `deps` read the last synced index without starting Gradle. If tracked inputs change or the freshness check fails, a warning goes to stderr and the query continues with its usual output and exit status. Detection is best effort. Run `classpath-surfer sync` after dependency changes even if there is no warning. A missing or incompatible index or manifest still blocks lookup.

The exporter disables Gradle's configuration cache and Isolated Projects only for the extraction command. Normal builds keep their existing settings. The init script lives in `.classpath-surfer/` and loads only during export.

Gradle resolution failures are recorded and reported by `sync`; they are not silently treated as empty classpaths. Selecting a classpath that failed to resolve is an error.

### Upgrade to 0.12.0

0.12.0 reads 0.11.0 indexes directly (format 3). Run `classpath-surfer sync` once to initialize the new freshness checks and clear the initial warning. Older formats rebuild automatically. Reserve `sync --rebuild` for an explicit full rebuild.

## CLI

```text
classpath-surfer find [NAME]   [--classpath] [--dependency] [--kind] [--access] [--limit]
classpath-surfer show <FQN>    [--classpath] [--dependency] [--lines <START:END>]
classpath-surfer deps [NAME]   [--classpath] [--limit]
classpath-surfer sync          [--rebuild]

Global:                        [--project-dir] [--json]
```

| Command | Purpose |
|---------|---------|
| `find` | Find symbols by name, FQN, or glob. With no `NAME`, list symbols allowed by the filters |
| `show` | Print source for one fully qualified symbol |
| `deps` | List dependencies, one GAV per line. `NAME` matches a substring or glob |
| `sync` | Always resolve classpaths with Gradle and update the index incrementally |

`--project-dir <PATH>` selects the Gradle project directory. `--json` selects structured JSON output. These are the only global options; text is the default everywhere.

### Select the exact classpath

A classpath belongs to one Gradle project and one configuration. Pass that exact pair to `--classpath`:

```bash
classpath-surfer find CircuitBreaker --classpath :app:runtimeClasspath
classpath-surfer deps httpclient --classpath :app:compileClasspath
```

The value uses Gradle's own notation: project path followed by configuration name. An exact classpath identifies the dependency versions resolved for that project and configuration, avoiding a same-named class from another project's version.

Without `--classpath`, commands cover **all collected classpaths** in the build. This is useful for broad discovery, but the same FQN can occur in multiple dependency versions.

An unknown classpath is an error that lists the valid classpaths for the project. A classpath that Gradle failed to resolve is also an error, not an empty result.

### Find symbols

```bash
# Search by simple name
classpath-surfer find ImmutableList

# CamelCase token matching finds ImmutableList, ImmutableMap, ImmutableSet, etc.
classpath-surfer find Immutable

# Search an FQN or FQN glob
classpath-surfer find com.google.common.collect.ImmutableList
classpath-surfer find "com.google.common.collect.Immutable*"

# Combine filters with AND
classpath-surfer find launch --kind method --dependency "org.jetbrains.kotlinx:*"
classpath-surfer find "Http*Client" --kind class --access public

# List symbols in a dependency without a NAME query
classpath-surfer find --dependency "com.google.guava:guava:*"

# Keep agent context and script input bounded
classpath-surfer find CircuitBreaker --classpath :app:runtimeClasspath --kind class --limit 20
```

`--dependency` narrows results by GAV pattern, `--kind` by symbol kind, and `--access` by access level. All supplied filters are combined with AND.

Text output contains one tab-separated result per line. The columns are **FQN**, **GAV**, **kind**, and **signature**, in that order. The first two columns can be passed directly to `show`:

```bash
classpath-surfer find CircuitBreaker --classpath :app:runtimeClasspath --kind class |
  while IFS=$'\t' read -r fqn gav _; do
    classpath-surfer show "$fqn" --dependency "$gav"
  done
```

### Show source

```bash
# A class: up to 200 lines, starting at its declaration
classpath-surfer show com.google.common.collect.ImmutableList

# A method or field: 25 lines on each side of the member
classpath-surfer show com.google.common.collect.ImmutableList.of

# Read an explicit source-file range
classpath-surfer show com.google.common.collect.ImmutableList --lines 201:400

# Restrict the lookup to one dependency version and one exact classpath
classpath-surfer show io.github.resilience4j.circuitbreaker.CircuitBreaker \
  --dependency io.github.resilience4j:resilience4j-circuitbreaker:2.1.0 \
  --classpath :app:runtimeClasspath
```

`show` uses a source JAR when available and otherwise decompiles with CFR (the default) or Vineflower. Kotlin source is shown as Kotlin when it is available.

`show` combines `--classpath` and `--dependency` with AND and never guesses between candidates:

- **One match:** print its source.
- **No match:** return a not-found error.
- **Several matches:** return an ambiguity error with a runnable command for each candidate.

For example, a build-wide lookup can find two versions:

```text
error: 2 dependencies contain io.github.resilience4j.circuitbreaker.CircuitBreaker
  classpath-surfer show io.github.resilience4j.circuitbreaker.CircuitBreaker --dependency io.github.resilience4j:resilience4j-circuitbreaker:2.1.0
  classpath-surfer show io.github.resilience4j.circuitbreaker.CircuitBreaker --dependency io.github.resilience4j:resilience4j-circuitbreaker:2.2.0
```

Choose the intended GAV, or narrow the original query with an exact `--classpath`, and run the corresponding command.

### List dependencies

```bash
# Every indexed dependency, one GAV per line
classpath-surfer deps

# Substring match
classpath-surfer deps httpclient

# Glob match
classpath-surfer deps "io.netty:*"

# Only dependencies on one exact classpath
classpath-surfer deps --classpath :app:runtimeClasspath --limit 50
```

### JSON and automation

Use the global `--json` flag when structured output is easier to consume than text:

```bash
classpath-surfer --json find CircuitBreaker --classpath :app:runtimeClasspath --limit 20
classpath-surfer --json show com.google.common.collect.ImmutableList --lines 1:200
classpath-surfer --project-dir /path/to/gradle-project deps guava
```

Only data goes to stdout. Diagnostics, match-count summaries, and truncation notices go to stderr. Result ordering is stable, and closing a pipe early does not cause a broken-pipe panic.

| Exit code | Meaning |
|-----------|---------|
| 0 | Success. `find` and `deps` also return 0 when they have no results |
| 1 | General failure |
| 2 | Usage error, such as invalid arguments |
| 3 | Resource unavailable, including a missing or incompatible index or manifest or an unmatched `show` symbol |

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

1. **Resolve** — `sync` collects the configured Gradle configurations for JVM modules in the main build and included builds. Source JARs are requested for exact dependency versions with `ArtifactResolutionQuery`.
2. **Record** — The manifest lists each artifact once and maps every exact project/configuration classpath to its ordered JAR list. Resolution failures are recorded explicitly.
3. **Parse and index** — Each unique JAR is parsed for class names, methods, fields, descriptors, access flags, and Kotlin metadata. Symbols refer to their JAR; classpath membership stays in the manifest.
4. **Query** — `--classpath` selects the JAR list for that exact project/configuration before symbols are filtered. Without it, queries span all collected classpaths.
5. **Update safely** — Each sync compares JARs with the previous manifest, deletes obsolete symbols, and publishes the new manifest after the index commit. Format changes trigger an automatic rebuild.

## Claude Code Integration

classpath-surfer ships as a [Claude Code plugin](https://claude.ai/claude-code) with one `/classpath-surfer` skill covering all four commands:

```text
/classpath-surfer find CircuitBreaker --classpath :app:runtimeClasspath
/classpath-surfer show com.google.common.collect.ImmutableList --lines 1:200
/classpath-surfer deps guava
/classpath-surfer sync
```

### Install the plugin

```bash
# Inside Claude Code
/plugin marketplace add https://github.com/rscarrera27/classpath-surfer
/plugin install classpath-surfer
```

After dependency edits, the coding agent runs `classpath-surfer sync` once per affected build before the next lookup or handoff, even without a warning. If a branch switch, an unexpected version, or a missing API raises doubts about the index, the agent can sync and retry even without a warning.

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

For build-from-source requirements, see [CONTRIBUTING.md](CONTRIBUTING.md).

## Contributing

Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for details.

## License

Licensed under the [Apache License, Version 2.0](LICENSE).

---

<div align="center">
<sub>Designed by a human. Built by <a href="https://claude.ai/claude-code">Claude Code</a>.</sub>
</div>
