# Contributing to classpath-surfer

[English](CONTRIBUTING.md) | [한국어](CONTRIBUTING_ko.md)

## Development Setup

- **Rust 1.94+** (MSRV) — install via [rustup](https://rustup.rs/)
- **protoc** (Protocol Buffers compiler) — required for building (`brew install protobuf` / `apt install protobuf-compiler`)
- **JDK** (optional) — required for end-to-end tests that invoke Gradle
- **[mise](https://mise.jdx.dev/)** (optional) — for automatic toolchain management

## Build & Test

```bash
cargo build --release
cargo clippy -- -D warnings
cargo fmt -- --check
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
```

Run `target/release/classpath-surfer --version` to verify the build. To install both `classpath-surfer` and `cpsurf` locally, run `cargo install --locked --path .`.

### Running Tests

```bash
# Unit + pure logic (no JDK required, runs everywhere)
cargo test --lib --test unit
cargo test --doc

# Integration (JDK 21 required)
cargo test --test integration --test integration_mutation --test cli

# JDK/Gradle compatibility matrix (CI runs this automatically)
JAVA_11_HOME=/path/to/jdk11 \
JAVA_17_HOME=/path/to/jdk17 \
JAVA_21_HOME=/path/to/jdk21 \
cargo test --locked --test matrix -- --test-threads=1
```

The Gradle tests look for `JAVA_21_HOME`, `JAVA_17_HOME`, or `JAVA_11_HOME`, then the corresponding Temurin installation in mise. Tests can skip when a JDK is missing. Add `-- --nocapture` to see skip messages.

## Where to make changes

| Area | Files |
|---|---|
| CLI parsing and output | `src/main.rs`, `src/cli/`, `src/output.rs`, `src/error.rs` |
| Gradle export and JAR identity | `src/gradle/`, `src/manifest/` |
| Symbol extraction and source lookup | `src/parser/`, `src/model/`, `src/source/` |
| Kotlin metadata | `proto/kotlin_metadata.proto`, `build.rs`, `scripts/sync-kotlin-proto.sh` |
| Search and index compatibility | `src/index/` |
| Configuration and freshness hints | `src/config.rs`, `src/staleness/` |
| Claude Code plugin | `.claude-plugin/`, `skills/classpath-surfer/SKILL.md`, `agents/classpath-surfer.md` |

See [docs/indexing.md](docs/indexing.md) for the index layout and update invariants.

## Adding a New Subcommand

1. Create a new module in `src/cli/` (for example, `src/cli/my_command.rs`).
2. Add a variant to the `Commands` enum in `src/main.rs`.
3. Define a serializable `XxxOutput` structure and have the handler return `Result<XxxOutput>`.
4. Add a bounded text renderer in `src/cli/render.rs`.
5. Add text/JSON dispatch in `main.rs`; the global `--json` option selects structured output.
6. Document stdout data, stderr diagnostics, stable ordering, empty-result behavior, and exit codes. Update the Claude Code skill and agent when the user workflow changes.

Keep the CLI agent-first: lookup commands must not invoke Gradle implicitly, output must be bounded or explicitly limited, and errors should suggest a concrete next command.

## Exit Code Conventions

| Code | Meaning |
|------|---------|
| 0 | Success, including empty `find` and `deps` results |
| 1 | General failure |
| 2 | Usage error (invalid arguments) |
| 3 | Missing resource, incompatible index, or no match for `show` |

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
3. Run the checks above and report the JDKs used and any skipped tests.
4. Open a pull request against `master`.
