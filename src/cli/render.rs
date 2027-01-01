//! Machine-friendly text output. Data goes to stdout; diagnostics go to stderr.

use std::io::{self, Write};

use crate::model::{DepsOutput, SearchOutput, ShowOutput, SyncOutput, format_lang_display};

/// Render `find` as `FQN\tGAV\tKIND\tSIGNATURE` records.
pub fn find(output: &SearchOutput) -> io::Result<()> {
    if output.total_matches == 0 {
        eprintln!(
            "No symbols found{}.",
            output
                .query
                .as_deref()
                .map(|query| format!(" for '{query}'"))
                .unwrap_or_default()
        );
        return Ok(());
    }
    if output.has_more {
        eprintln!(
            "{} matches, showing {}. Narrow with --kind, --classpath or --dependency, or raise --limit.",
            output.total_matches,
            output.results.len()
        );
    }
    let stdout = io::stdout();
    let mut stdout = stdout.lock();
    for result in &output.results {
        writeln!(
            stdout,
            "{}\t{}\t{}\t{}",
            result.fqn, result.gav, result.symbol_kind, result.signature.java
        )?;
    }
    Ok(())
}

/// Render `deps` as exactly one GAV per line.
pub fn deps(output: &DepsOutput) -> io::Result<()> {
    if output.total_count == 0 {
        eprintln!("No dependencies found.");
        return Ok(());
    }
    if output.has_more {
        eprintln!(
            "{} dependencies, showing {}. Narrow with NAME or --classpath, or raise --limit.",
            output.total_count,
            output.dependencies.len()
        );
    }
    let stdout = io::stdout();
    let mut stdout = stdout.lock();
    for dependency in &output.dependencies {
        writeln!(stdout, "{}", dependency.gav)?;
    }
    Ok(())
}

/// Render bounded source with original line numbers.
pub fn show(output: &ShowOutput) -> io::Result<()> {
    let language = format_lang_display(&output.primary.language);
    if output.primary.source.has_source() {
        eprintln!(
            "// Source ({language}): {}",
            output.primary.source.source_path().unwrap_or("unknown")
        );
    } else {
        eprintln!("// Decompiled ({language}, matching source unavailable)");
    }
    eprintln!("// GAV: {}", output.gav);

    let stdout = io::stdout();
    let mut stdout = stdout.lock();
    if let Some(focus) = &output.primary.focus {
        if focus.end_line < focus.total_lines {
            eprintln!(
                "// Lines {}-{} of {}. Use --lines {}:{} for another range.",
                focus.start_line,
                focus.end_line,
                focus.total_lines,
                focus.end_line + 1,
                focus.end_line + 200
            );
        }
        for (index, line) in output.primary.content.lines().enumerate() {
            writeln!(stdout, "{:>5} | {line}", focus.start_line + index)?;
        }
    } else {
        writeln!(stdout, "{}", output.primary.content)?;
    }
    Ok(())
}

/// Report sync diagnostics without contaminating stdout in text mode.
pub fn sync(output: &SyncOutput) -> io::Result<()> {
    if !output.failures.is_empty() {
        eprintln!(
            "Some classpaths failed to resolve. Fix the reported problems and run `classpath-surfer sync` again."
        );
    } else if output.mode == "up_to_date" {
        eprintln!("Index is up to date.");
    } else {
        eprintln!(
            "Sync complete ({}): {} artifacts, {} symbols.",
            output.mode, output.artifacts_processed, output.symbols_indexed
        );
    }
    for failure in &output.failures {
        eprintln!(
            "Resolution failed for {}: {}",
            failure.classpath, failure.cause
        );
    }
    Ok(())
}
