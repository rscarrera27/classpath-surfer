<div align="center">

# classpath-surfer

**Fast dependency symbol search for Gradle Java/Kotlin projects**

[![CI](https://github.com/rscarrera27/classpath-surfer/actions/workflows/ci.yml/badge.svg)](https://github.com/rscarrera27/classpath-surfer/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.94%2B-orange.svg)](https://www.rust-lang.org/)

Index every class, method, and field from your resolved classpath,<br>
then search them instantly — from the CLI or directly inside [Claude Code](https://claude.ai/claude-code).

[English](README.md) | [한국어](README_ko.md)

<!-- TODO: Add demo GIF here — record TUI search + show with asciinema + agg -->

</div>

> [!WARNING]
> This project is in **alpha** stage. APIs, CLI flags, index format, and configuration schema are subject to breaking changes without notice. Use at your own risk and expect rough edges. Bug reports and feedback are very welcome!

---

## Why

Coding agents (like Claude Code) working on Gradle Java/Kotlin projects repeatedly struggle with external library symbols — blindly crawling `~/.gradle/caches/`, accessing artifacts outside the actual classpath, decompiling classes when source JARs exist, and rediscovering this fragile workflow from scratch every time.

**classpath-surfer** solves this by building a local [Tantivy](https://github.com/quickwit-oss/tantivy) full-text index over all symbols in your resolved classpath. Agents (and humans) can search symbols and read source code instantly.

## Features

| | Feature | Description |
|---|---------|-------------|
| :mag: | **Symbol search** | Smart search with auto FQN detection, CamelCase token splitting, and prefix matching — filter by kind, dependency, access level, or classpath |
| :zap: | **Fast indexing** | Auto-extract Gradle project classpath and index all symbols in seconds with parallel JAR parsing via rayon; incremental updates via GAV-level diff |
| :globe_with_meridians: | **Kotlin signatures** | Decode `@kotlin.Metadata` protobuf to display native Kotlin signatures like `suspend fun` and `data class` |
| :package: | **JVM-language agnostic** | Java, Kotlin, Scala, Groovy, Clojure — search symbols from dependencies written in any JVM language |
| :page_facing_up: | **Source code lookup** | Auto-focus on a symbol with surrounding context; source JARs when available, otherwise on-demand CFR/Vineflower decompilation — Kotlin shows original `.kt` source with a secondary decompiled Java view |
| :robot: | **AI agent integration** | `--agentic` JSON output with classified exit codes for any AI agent; optional Claude Code plugin for slash-command skills |

## Quick Start

### Install

> [!NOTE]
> Pre-built binaries are currently available for **Apple Silicon (aarch64) only**. For other platforms or building from source, see [CONTRIBUTING.md](CONTRIBUTING.md).

```bash
brew install rscarrera27/tap/classpath-surfer
```

The binary is also installed as **`cpsurf`** — a short alias you can use anywhere in place of `classpath-surfer`:

```bash
cpsurf search symbol ImmutableList   # same as: classpath-surfer search symbol ImmutableList
```

### Set up a project

```bash
cd your-gradle-project
classpath-surfer index init      # writes config, Gradle init script, then runs initial refresh

# Verify the index was built
classpath-surfer index status
# → 38 dependencies, 77,219 symbols indexed, 2.1 MB on disk
```

The exporter disables Gradle’s configuration cache and Isolated Projects only for the extraction command. Normal builds keep their existing settings. The init script lives in `.classpath-surfer/` and loads only during export.

If the initial export fails, `index init` exits with an error. Fix the Gradle error and retry with `classpath-surfer index refresh`.

### Upgrade an existing project

**Every index built before 0.7.0** lacks a format version. After upgrading the CLI, run these commands once in each project root.

```bash
classpath-surfer index refresh
classpath-surfer index status
```

The first refresh rebuilds the entire index even if dependencies are unchanged. You can omit `--force` and skip `index clean`. Check for `Index version: 1` and `Stale: no`. Future CLI releases can reuse the index while its format version stays the same.

In `index status --agentic`, `index_version` is the stored integer or `null` for an unversioned index. `required_index_version` is the format the CLI expects. If they differ, search and source lookup return `INDEX_OUTDATED`. Run `index refresh` and retry the original command.

### Find a symbol

```bash
# Search by name
classpath-surfer search symbol ImmutableList

# CamelCase token matching — finds ImmutableList, ImmutableMap, ImmutableSet, etc.
classpath-surfer search symbol Immutable

# Find coroutine launchers in kotlinx-coroutines
classpath-surfer search symbol launch --type method --dependency "org.jetbrains.kotlinx:*"

# List all symbols in a specific dependency
classpath-surfer search symbol --dependency "com.google.guava:guava:*"

# Glob search for HTTP client classes
classpath-surfer search symbol "Http*Client" --type class

# Filter by classpath (compile, runtime, testCompile, testRuntime, ...)
classpath-surfer search symbol Annotation --type class --classpath compile

# FQN-like queries are auto-detected
classpath-surfer search symbol com.google.common.collect.ImmutableList
```

### Read the source

```bash
# Show source — auto-focuses on the symbol with 25 lines of context
classpath-surfer show com.google.common.collect.ImmutableList
classpath-surfer show com.google.common.collect.ImmutableList.of

# Widen context / show the full file
classpath-surfer show com.google.common.collect.ImmutableList --context 50
classpath-surfer show com.google.common.collect.ImmutableList --full

# Kotlin sources display original .kt files (suspend fun, data class, etc.)
classpath-surfer show kotlinx.coroutines.CoroutineScope
```

If a `-sources.jar` is available it will be used; otherwise the class is decompiled with CFR (default) or Vineflower.

### Browse dependencies

```bash
# List indexed dependencies with symbol counts and classpaths
classpath-surfer search dep

# Filter by GAV pattern
classpath-surfer search dep "io.netty:*"

# Show only runtime dependencies
classpath-surfer search dep --classpath runtime
```

### Browse packages

```bash
# List indexed Java packages with symbol counts
classpath-surfer search pkg

# Filter by package pattern
classpath-surfer search pkg "com.google.*"

# Packages from a specific dependency
classpath-surfer search pkg --dependency "com.google.code.gson:gson:*"

# Filter by classpath
classpath-surfer search pkg --classpath compile
```

Package searches return an empty list when nothing matches. After a refresh, dependencies and packages with no remaining symbols disappear from the browser.

### AI agent / script integration

```bash
# All commands support --agentic for structured JSON output
classpath-surfer search symbol ImmutableList --agentic
classpath-surfer show com.google.common.collect.ImmutableList --agentic

# Non-TTY automatically outputs plain text (pipe-friendly)
classpath-surfer search symbol ImmutableList | head
```

## Commands

| Command | Description |
|---------|-------------|
| `search symbol <query>` | Search for symbols in the index |
| `search dep [pattern]` | List indexed dependencies with symbol counts |
| `search pkg [pattern]` | List indexed Java packages |
| `show <fqn>` | Display source code for a symbol (focuses on the target symbol by default) |
| `index init` | Install Gradle init script, default config, and run initial refresh |
| `index refresh` | Extract classpath via Gradle and build/update the symbol index (skips Gradle when fresh; use `--force` to override) |
| `index status` | Check the index format version, freshness, dependency and symbol counts, and disk usage |
| `index clean` | Remove index data |
| `--agentic` | Global flag: emit structured JSON output for AI agents and scripts |

## Performance

Benchmarked on Macbook Pro 2023(M2 Pro, 32GB) with a 42-dependency project (156,116 symbols including Guava, Spring Core, Ktor, kotlinx-coroutines, OkHttp, and more):

### Search latency

| Query type | Latency |
|-----------|---------|
| Simple keyword (`ImmutableList`) | **872 µs** |
| FQN exact match | **14 µs** |
| Glob (`Immutable*`) | **476 µs** |
| With type filter | **848 µs** |
| With dependency filter | **873 µs** |

### Indexing speed

| Operation | Time |
|-----------|------|
| Full refresh (42 deps, 156K symbols) | **1.88 s** |
| Incremental refresh (1 dep removed) | **638 ms** |
| No-op refresh (up to date) | **177 µs** |

<details>
<summary>Reproduce these benchmarks</summary>

```bash
cargo bench --bench search
cargo bench --bench refresh
```

</details>

## How It Works

```mermaid
graph TD
    A["Gradle project\n(gradlew)"] -- "init script injects\nclasspathSurferExport task" --> B["classpath-manifest.json"]
    B --> C1["JAR #1"]
    B --> C2["JAR #2"]
    B --> CN["JAR #N"]
    C1 -- "cafebabe .class\n+ Kotlin metadata" --> D
    C2 -- "parse symbols" --> D
    CN --> D
    D["Tantivy full-text index\nFQN · name · camelCase tokens"]
    D --> E1["search\n(TUI / plain / JSON)"]
    D --> E2["show\n(source)"]
    D --> E3["status\n(staleness)"]
```

1. **Extract** — Gradle resolves `compileClasspath` and `runtimeClasspath` for JVM modules in the main build and builds included via `includeBuild`. Only module exports from the current run are merged into `classpath-manifest.json`.
2. **Parse** — Each JAR is opened with the `cafebabe` crate. Every `.class` file is parsed to extract class names, methods, fields, descriptors, and access flags. For Kotlin classes, the `@kotlin.Metadata` annotation is decoded via protobuf (prost) to produce Kotlin-native signatures. The `SourceFile` attribute is used to detect the source language.
3. **Index** — Extracted symbols are written into a Tantivy index with fields for FQN, simple name, camelCase-split tokens, kind, signature, and GAV.
4. **Search** — Tantivy applies the classpath filter before counting matches and selecting a page of results.
5. **Staleness** — The CLI checks the index version first, then the root lockfile hash and build-file timestamps across participating projects. When inputs change, `index refresh` resolves dependencies again and updates the index incrementally.

## Claude Code Integration

classpath-surfer ships as a [Claude Code plugin](https://claude.ai/claude-code) with three skills that mirror CLI commands:

| Skill | Usage |
|-------|-------|
| `/search-classpath <query>` | Search for symbols, dependencies, or packages |
| `/show-classpath-source <fqn>` | Show source code for a fully qualified symbol |
| `/classpath-index [action]` | Manage the symbol index (init, refresh, status, clean) |

### Install the plugin

```bash
# Inside Claude Code
/plugin marketplace add https://github.com/rscarrera27/classpath-surfer
/plugin install classpath-surfer
```

This lets Claude Code discover and read dependency APIs without you having to look them up manually.

## Configuration

`classpath-surfer index init` creates `.classpath-surfer/config.json` if it is missing. Existing settings are preserved.

```json
{
  "decompiler": "cfr",
  "decompiler_jar": null,
  "configurations": ["compileClasspath", "runtimeClasspath"],
  "no_decompile": false,
  "gradle_timeout": null
}
```

| Field | Description |
|-------|-------------|
| `decompiler` | `"cfr"` or `"vineflower"` |
| `decompiler_jar` | Explicit path to the decompiler JAR. If unset, reads `CFR_JAR` or `VINEFLOWER_JAR` env var |
| `configurations` | Gradle configurations to resolve |
| `no_decompile` | `false` (default). When `true`, fail instead of decompiling if no source JAR |
| `gradle_timeout` | Gradle execution timeout in seconds. Default: 300 (5 minutes). Also settable via `--timeout` |

CLI flags (`--decompiler`, `--configurations`, `--no-decompile`) override config file values when provided.

## Requirements

- **Gradle 7.x, 8.x and 9.x** JVM projects are supported. The CLI uses the project's `gradlew` when available and falls back to `gradle` on `PATH`.
- Indexing requires a [JDK compatible with your Gradle version](https://docs.gradle.org/current/userguide/compatibility.html). Decompilation via `show` also uses Java.

### Compatibility tests

| Gradle | JDKs tested | Coverage |
|---|---|---|
| 7.0 | 11 | Composite builds and incremental refresh |
| 7.6.4 | 17 | Java and Kotlin dependencies |
| 8.0 | 17 | Composite builds and incremental refresh |
| 8.5, 8.14 | 17, 21 | Java and Kotlin dependencies |
| 8.14, 9.9.4 | 21 | Composite builds and incremental refresh |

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
