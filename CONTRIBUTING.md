# Contributing to classpath-surfer

Thank you for your interest in contributing to classpath-surfer! This guide will help you get started.

## Development Setup

- **Rust 1.94+** (MSRV) — install via [rustup](https://rustup.rs/)
- **protoc** (Protocol Buffers compiler) — required for building (`brew install protobuf` / `apt install protobuf-compiler`)
- **JDK** (optional) — required for end-to-end tests that invoke Gradle
- **[mise](https://mise.jdx.dev/)** (optional) — for automatic toolchain management

## Build & Test

```bash
cargo build              # Build the project (includes proto compilation)
cargo clippy             # Lint
cargo fmt -- --check     # Check formatting
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps  # Doc build verification
```

### Running Tests

```bash
# Unit + pure logic (no JDK required, runs everywhere)
cargo test --test unit

# Integration (JDK 21 required)
cargo test --test integration --test integration_mutation --test cli

# JDK/Gradle compatibility matrix (CI runs this automatically)
JAVA_11_HOME=/path/to/jdk11 \
JAVA_17_HOME=/path/to/jdk17 \
JAVA_21_HOME=/path/to/jdk21 \
cargo test --locked --test matrix -- --test-threads=1
```

All checks must pass before submitting a PR.

## Architecture Overview

classpath-surfer follows a pipeline architecture:

1. **Gradle init script** (`src/gradle/`) — injected into the target build to resolve each configured project/configuration classpath. It requests source JARs for exact dependency versions with `ArtifactResolutionQuery` and records resolution failures.
2. **Classpath manifest** (`src/manifest/`) — stores each artifact once, maps exact Gradle classpaths to ordered artifact lists, and records failures. Artifacts are identified by JAR rather than GAV alone; local JAR identity also uses file size and modification time.
3. **JAR parsing** (`src/parser/`) — scans every unique JAR and parses `.class` files with `cafebabe` to extract classes, methods, fields, descriptors, and access flags. Kotlin `@kotlin.Metadata` is decoded via protobuf (prost) to produce Kotlin-native signatures.
4. **Tantivy indexing** (`src/index/`) — writes symbols with their FQN, name, kind, signature, and JAR identity. Exact classpath membership remains in the manifest rather than being duplicated into every symbol.
5. **Source resolution** (`src/source/`) — reads source JARs when available; otherwise, classes are decompiled on demand with CFR or Vineflower according to `config.json`.
6. **Output rendering** (`src/cli/`, `src/output.rs`) — emits bounded text by default and structured JSON with the global `--json` option. Data goes to stdout; diagnostics and truncation notices go to stderr.
7. **Staleness detection** (`src/staleness/`) — compares the exported `configurations` hash, lockfiles, Gradle properties and wrapper versions, project build files, and convention plugin scripts from included builds against the index taken during `sync`. Decompiler-only and timeout settings do not invalidate the index.
8. **Error handling** (`src/error.rs`) — provides classified exit codes, machine-readable error codes, and actionable next steps for agents. Unknown or unresolved classpaths and ambiguous `show` matches are errors rather than empty or guessed results.

See [docs/indexing.md](docs/indexing.md) for the index layout and update invariants.

## Adding a New Subcommand

1. Create a new module in `src/cli/` (for example, `src/cli/my_command.rs`).
2. Add a variant to the `Commands` enum in `src/cli/mod.rs`.
3. Define a serializable `XxxOutput` structure and have the handler return `Result<XxxOutput>`.
4. Add a bounded text renderer in `src/cli/render.rs`.
5. Add text/JSON dispatch in `main.rs`; the global `--json` option selects structured output.
6. Document stdout data, stderr diagnostics, stable ordering, empty-result behavior, and exit codes. Update the Claude Code skill and agent when the user workflow changes.

Keep the CLI agent-first: lookup commands must not invoke Gradle implicitly, output must be bounded or explicitly limited, and errors should suggest a concrete next command.

## Index Schema Changes

If you modify the Tantivy index schema in `src/index/schema.rs`, you **must** update the reader (`src/index/reader.rs`), writer (`src/index/writer.rs`), and the `REQUIRED_FIELDS` constant in `src/index/compat.rs` to stay in sync.

Increment the integer `INDEX_VERSION` in `src/index/compat.rs` when schema, symbol extraction, or classpath collection changes require rebuilding existing documents, **even if the schema itself is unchanged**. Keep it unchanged for compatible releases. Verify that an incompatible index produces an actionable error and that `sync` performs the required rebuild.

When changing updates, preserve these invariants:

- Delete a JAR's existing symbols before adding its replacements so retries cannot duplicate documents.
- Identify artifacts by JAR, not only by GAV, so classifiers and same-GAV files are not dropped.
- Replace the manifest only after the index commit succeeds.
- Keep exact classpath membership in the manifest and apply it before filtering symbols.

## Code Style

- **Rust edition 2024**, MSRV 1.94
- Use `anyhow::Result` as the return type for all fallible functions.
- User-facing messages go to **stderr** (`eprintln!`); data output goes to **stdout** (`println!`).
- Use **clap derive macros** for CLI argument parsing.
- `#![deny(missing_docs)]` is enabled — all `pub` items must have `///` doc comments.
- User-facing documentation (README, CONTRIBUTING, GitHub templates) is maintained in both English and Korean.

## PR Process

1. Fork the repository and create a feature branch.
2. Make your changes.
3. Ensure all checks pass: `cargo fmt -- --check && cargo clippy -- -D warnings && cargo test --test unit`.
4. Open a pull request against `master`.

## Project Structure

```text
project root
├── .claude-plugin/      # Claude Code plugin manifest & marketplace config
├── agents/              # Consolidated Claude Code agent definition
├── skills/              # Consolidated Claude Code skill (SKILL.md)
├── build.rs             # Proto compilation (prost-build)
├── docs/                # Indexing design and development documentation
├── proto/               # Kotlin metadata protobuf schema
├── scripts/             # Helper scripts (proto sync)
└── src/
    ├── main.rs          # CLI entrypoint (clap)
    ├── cli/             # Subcommand handlers + text renderers
    ├── config.rs        # .classpath-surfer/config.json
    ├── error.rs         # Classified CLI error types (exit codes, error codes)
    ├── gradle/          # Init script & Gradle runner
    ├── index/           # Tantivy schema, reader, writer
    ├── manifest/        # Artifact, exact-classpath, and failure manifest model
    ├── model/           # Core types and structured command output
    ├── output.rs        # Text/JSON output helpers
    ├── parser/          # JAR / .class / descriptor / Kotlin metadata parsing
    ├── source/          # Source resolver & decompiler integration
    └── staleness/       # Lockfile and build-script change detection
```

## Project Root Files

| Path | Description |
|------|-------------|
| `build.rs` | Proto compilation via prost-build (runs automatically during `cargo build`) |
| `proto/` | Kotlin metadata protobuf schema (`kotlin_metadata.proto`) |
| `scripts/` | Helper scripts (e.g., `sync-kotlin-proto.sh` for upstream proto sync) |
| `docs/indexing.md` | Manifest layout, indexing flow, and rebuild invariants |

## Exit Code Conventions

| Code | Meaning |
|------|---------|
| 0 | Success, including empty `find` and `deps` results |
| 1 | General failure |
| 2 | Usage error (invalid arguments) |
| 3 | Resource unavailable, including a missing or incompatible index or manifest or an unmatched `show` symbol |
