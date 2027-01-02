//! Machine-friendly text output. Data goes to stdout; diagnostics go to stderr.

use std::io::{self, Write};

use crate::model::{SearchOutput, ShowOutput, SyncOutput, format_lang_display};

/// Render one tab-separated record per symbol, with fixed columns even without sources.
pub fn find(output: &SearchOutput) -> io::Result<()> {
    if output.total_matches == 0 {
        crate::output::info(format_args!("No symbols found."));
        return Ok(());
    }
    if output.has_more {
        crate::output::warning(format_args!(
            "{} matches, showing {}. Narrow with --kind, --classpath or --dependency, or raise --limit.",
            output.total_matches,
            output.results.len()
        ));
    }
    let stdout = io::stdout();
    let mut stdout = stdout.lock();
    for row in &output.results {
        let classpaths = row.classpaths.join(",");
        let source_jar = row
            .source_jar
            .as_deref()
            .map(|path| path.to_string_lossy())
            .unwrap_or_default();
        write_record(
            &mut stdout,
            [
                &row.gav,
                &row.fqn,
                row.symbol_kind.as_str(),
                &row.signature.java,
                &classpaths,
                &row.jar,
                &source_jar,
                &row.source_path,
            ],
        )?;
    }
    Ok(())
}

// Preserve empty trailing columns and keep control characters inside their field.
fn write_record(out: &mut impl Write, fields: [&str; 8]) -> io::Result<()> {
    for (i, field) in fields.iter().enumerate() {
        if i != 0 {
            out.write_all(b"\t")?;
        }
        if field.contains(['\t', '\r', '\n']) {
            write!(
                out,
                "{}",
                field
                    .replace('\t', "\\t")
                    .replace('\r', "\\r")
                    .replace('\n', "\\n")
            )?;
        } else {
            out.write_all(field.as_bytes())?;
        }
    }
    out.write_all(b"\n")
}

/// Keep stdout usable as source text, including when piped to another command.
pub fn show(output: &ShowOutput) -> io::Result<()> {
    let view = &output.view;
    let language = format_lang_display(&view.language);
    if let Some(path) = view.source.source_path() {
        crate::output::info(format_args!("Source ({language}): {path}"));
    } else {
        crate::output::info(format_args!("Decompiled ({language})"));
    }
    if let Some(focus) = &view.focus {
        crate::output::info(format_args!(
            "Lines {}-{} of {}",
            focus.start_line, focus.end_line, focus.total_lines
        ));
    }
    let stdout = io::stdout();
    let mut stdout = stdout.lock();
    stdout.write_all(view.content.as_bytes())?;
    if !view.content.is_empty() && !view.content.ends_with('\n') {
        writeln!(stdout)?;
    }
    Ok(())
}

/// Report sync diagnostics without contaminating stdout in text mode.
pub fn sync(output: &SyncOutput) -> io::Result<()> {
    if !output.failures.is_empty() {
        crate::output::warning(format_args!(
            "Some classpaths failed to resolve. Fix the reported problems and run `classpath-surfer sync` again."
        ));
    } else if output.mode == "up_to_date" {
        crate::output::info(format_args!("Index is up to date."));
    } else {
        crate::output::info(format_args!(
            "Sync complete ({}): {} artifacts, {} symbols.",
            output.mode, output.artifacts_processed, output.symbols_indexed
        ));
    }
    for failure in &output.failures {
        crate::output::failure(format_args!(
            "Resolution failed for {}: {}",
            failure.classpath, failure.cause
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn tsv_keeps_empty_fields_and_escapes_record_separators() {
        let mut out = Vec::new();
        super::write_record(
            &mut out,
            [
                "g:a:v",
                "a.B",
                "class",
                "public class B",
                ":app:compileClasspath",
                "a\tb\r\nc.jar",
                "",
                "",
            ],
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.lines().count(), 1);
        let cols: Vec<_> = text.lines().next().unwrap().split('\t').collect();
        assert_eq!(cols.len(), 8);
        assert_eq!(&cols[5..], &[r"a\tb\r\nc.jar", "", ""]);
    }
}
