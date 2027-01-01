//! Agent-first dependency symbol search for Gradle Java/Kotlin projects.
//!
//! Gradle exports exact project/configuration classpaths into a normalized JAR
//! manifest. Classfiles are parsed into a Tantivy index keyed by JAR, and the
//! `find`, `show`, `deps`, and `sync` handlers expose bounded text or JSON output.

#![deny(missing_docs)]

/// Four CLI command handlers and shared freshness checks.
pub mod cli;
/// Per-project decompiler and Gradle settings.
pub mod config;
/// Classified CLI errors and exit codes.
pub mod error;
/// Gradle init script and process runner.
pub mod gradle;
/// Tantivy schema, reader, and writer.
pub mod index;
/// Normalized JAR/classpath manifest and incremental diff.
pub mod manifest;
/// Shared symbol, signature, and output types.
pub mod model;
/// JSON output and broken-pipe helpers.
pub mod output;
/// JAR, classfile, descriptor, and Kotlin metadata parsing.
pub mod parser;
/// Source JAR extraction and decompilation.
pub mod source;
/// Build input and local artifact freshness checks.
pub mod staleness;
