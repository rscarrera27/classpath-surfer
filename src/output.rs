//! JSON emission and closed-pipe handling.

use std::io::Write;

use serde::Serialize;

/// Serialize one JSON value followed by a newline.
pub fn emit_json<T: Serialize>(value: &T) -> anyhow::Result<()> {
    let stdout = std::io::stdout();
    let mut stdout = stdout.lock();
    serde_json::to_writer(&mut stdout, value)?;
    stdout.write_all(b"\n")?;
    Ok(())
}

/// Emit a structured JSON error and exit with its classified status.
pub fn emit_json_error(error: &anyhow::Error) -> ! {
    let cli_error = error.downcast_ref::<crate::error::CliError>();
    let code = cli_error.map(|error| error.error_code).unwrap_or("UNKNOWN");
    let exit_code = cli_error.map(|error| error.exit_code).unwrap_or(1);
    let retryable = cli_error.map(|error| error.retryable).unwrap_or(false);
    let mut value = serde_json::json!({
        "success": false,
        "error_code": code,
        "error": format!("{error:#}"),
        "retryable": retryable,
    });
    if let Some(error) = cli_error
        && let Some(names) = &error.valid_classpaths
    {
        value["valid_classpaths"] = serde_json::json!(names);
        value["error"] = serde_json::json!(error.message);
    }
    if let Some(command) = cli_error.and_then(|error| error.suggested_command.as_deref()) {
        value["suggested_command"] = serde_json::Value::String(command.to_string());
    }
    if let Some(error) = cli_error.filter(|e| !e.suggested_commands.is_empty()) {
        value["error"] = serde_json::json!(error.message);
        value["suggested_commands"] = serde_json::json!(error.suggested_commands);
    }
    if let Ok(json) = serde_json::to_vec(&value) {
        let _ = std::io::stdout().write_all(&json);
        let _ = std::io::stdout().write_all(b"\n");
    }
    std::process::exit(exit_code)
}

/// Return whether an error chain represents a downstream closed pipe.
pub fn is_broken_pipe(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|error| error.kind() == std::io::ErrorKind::BrokenPipe)
    })
}

/// Print an informational message to stderr, with color only on a terminal.
pub fn info(message: std::fmt::Arguments<'_>) {
    diagnostic("36", message);
}

/// Print a warning to stderr.
pub fn warning(message: std::fmt::Arguments<'_>) {
    diagnostic("33", message);
}

/// Print a failure to stderr.
pub fn failure(message: std::fmt::Arguments<'_>) {
    diagnostic("31", message);
}

fn diagnostic(color: &str, message: std::fmt::Arguments<'_>) {
    use std::io::IsTerminal;
    if std::io::stderr().is_terminal()
        && std::env::var_os("NO_COLOR").is_none()
        && std::env::var("TERM").as_deref() != Ok("dumb")
    {
        eprintln!("\x1b[{color}m{message}\x1b[0m");
    } else {
        eprintln!("{message}");
    }
}
