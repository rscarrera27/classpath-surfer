use std::path::PathBuf;

use clap::{Parser, Subcommand};
use serde::Serialize;

use classpath_surfer::cli;
use classpath_surfer::error::CliError;
use classpath_surfer::model::{AccessLevel, SearchQuery, SymbolKind};
use classpath_surfer::output;

fn long_version() -> &'static str {
    concat!(env!("CARGO_PKG_VERSION"), " (", env!("GIT_SHA"), ")")
}

#[derive(Parser)]
#[command(name = "classpath-surfer", version, long_version = long_version())]
#[command(about = "Find Gradle dependency symbols and show their source")]
struct Cli {
    /// Gradle project directory.
    #[arg(long, global = true, default_value = ".")]
    project_dir: PathBuf,

    /// Emit structured JSON instead of text.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Search case-sensitive FQNs using exact names or glob patterns.
    ///
    /// Headerless TSV columns: gav, symbol, kind, signature, classpaths, jar,
    /// source_jar, source_path. Missing paths leave empty fields.
    /// Use --json for structured results.
    Find {
        /// FQN without parameters, e.g. '*.Gson#fromJson'. Omit to list symbols.
        #[arg(value_name = "FQN_GLOB")]
        name: Option<String>,

        /// Symbol kinds (class, method, field), comma-separated.
        #[arg(long, value_delimiter = ',')]
        kind: Vec<SymbolKind>,

        /// Access levels, comma-separated; use all to disable filtering.
        #[arg(long, value_delimiter = ',', default_values_t = vec![AccessLevel::Public])]
        access: Vec<AccessLevel>,

        /// Maximum results.
        #[arg(long, default_value_t = 20)]
        limit: usize,

        /// Exact Gradle classpath, e.g. :app:runtimeClasspath.
        #[arg(long)]
        classpath: Option<String>,
        /// Dependency GAV or glob.
        #[arg(long)]
        dependency: Option<String>,
    },

    /// Show source for exactly one class, method, or field.
    Show {
        /// Optionally restrict lookup to an exact Gradle classpath.
        #[arg(long)]
        classpath: Option<String>,
        /// Exact GAV or local artifact identifier from a find result.
        gav: String,
        /// Exact FQN or symbol from find. No wildcards in this argument.
        ///
        /// Omit parameter types when the name is unique. Examples include
        /// com.google.gson.Gson, 'com.google.gson.Gson#newBuilder' and
        /// 'com.google.gson.Gson#fromJson(java.lang.String,java.lang.Class)'.
        #[arg(value_name = "FQN_OR_SYMBOL")]
        fqn: String,

        /// Inclusive one-based range in the original or decompiled file.
        #[arg(long, value_name="START:END", value_parser=parse_lines)]
        lines: Option<(usize, usize)>,
    },

    /// Always run Gradle to resolve classpaths and update the index incrementally.
    Sync {
        /// Discard and rebuild every symbol document.
        #[arg(long)]
        rebuild: bool,
    },
}

fn main() {
    let cli = Cli::parse();
    let project_dir = match std::fs::canonicalize(&cli.project_dir) {
        Ok(path) => path,
        Err(error) => {
            let error: anyhow::Error = CliError::general(
                "INVALID_PROJECT_DIR",
                format!(
                    "Failed to resolve project directory '{}': {error}",
                    cli.project_dir.display()
                ),
            )
            .into();
            if cli.json {
                output::emit_json_error(&error);
            }
            output::failure(format_args!("error: {error:#}"));
            std::process::exit(1);
        }
    };

    let json = cli.json;
    let result = dispatch(cli, &project_dir);
    if let Err(error) = result {
        if output::is_broken_pipe(&error) {
            return;
        }
        if json {
            output::emit_json_error(&error);
        }
        output::failure(format_args!("error: {error:#}"));
        let exit_code = error
            .downcast_ref::<CliError>()
            .map(|error| error.exit_code)
            .unwrap_or(1);
        std::process::exit(exit_code);
    }
}

fn dispatch(cli: Cli, project_dir: &std::path::Path) -> anyhow::Result<()> {
    let json = cli.json;
    match cli.command {
        Commands::Find {
            name,
            kind,
            access,
            limit,
            classpath,
            dependency,
        } => {
            let access = if access.contains(&AccessLevel::All) {
                Vec::new()
            } else {
                access
            };
            let query = SearchQuery {
                query: name.as_deref(),
                symbol_types: &kind,
                limit,
                dependency: dependency.as_deref(),
                access_levels: &access,
                jars: None,
            };
            render(
                json,
                cli::find::run(project_dir, &query, classpath.as_deref()),
                cli::render::find,
            )
        }
        Commands::Show {
            fqn,
            classpath,
            gav,
            lines,
        } => {
            let config = classpath_surfer::config::Config::load(project_dir)?;
            let options = cli::show::ShowOptions {
                fqn: &fqn,
                classpath: classpath.as_deref(),
                gav: &gav,
                lines,
                decompiler: config.decompiler,
                decompiler_jar: config.decompiler_jar.as_deref(),
                no_decompile: config.no_decompile,
            };
            render(
                json,
                cli::show::run(project_dir, &options),
                cli::render::show,
            )
        }
        Commands::Sync { rebuild } => render(
            json,
            cli::sync::run(project_dir, rebuild),
            cli::render::sync,
        ),
    }
}

fn render<T: Serialize>(
    json: bool,
    result: anyhow::Result<T>,
    text: impl FnOnce(&T) -> std::io::Result<()>,
) -> anyhow::Result<()> {
    let output = result?;
    if json {
        output::emit_json(&output)
    } else {
        text(&output)?;
        Ok(())
    }
}

fn parse_lines(value: &str) -> Result<(usize, usize), String> {
    let range = value
        .split_once(':')
        .and_then(|(start, end)| Some((start.parse().ok()?, end.parse().ok()?)));
    range
        .filter(|&(start, end)| start > 0 && start <= end)
        .ok_or_else(|| "expected START:END with 1 <= START <= END".to_owned())
}
