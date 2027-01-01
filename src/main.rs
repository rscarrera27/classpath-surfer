use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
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

#[derive(Args)]
struct SymbolFilters {
    /// Exact Gradle classpath, such as :app:runtimeClasspath.
    #[arg(long)]
    classpath: Option<String>,

    /// Dependency GAV glob.
    #[arg(long)]
    dependency: Option<String>,
}

#[derive(Subcommand)]
enum Commands {
    /// Find symbols by name, FQN, or glob.
    Find {
        /// Symbol name, FQN, or glob. Omit to list symbols.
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

        #[command(flatten)]
        filters: SymbolFilters,
    },

    /// Show bounded source for one uniquely matched symbol.
    Show {
        /// Class, method, or field FQN.
        fqn: String,

        /// Inclusive 1-based source range, START:END.
        #[arg(long, value_parser = parse_lines)]
        lines: Option<(usize, usize)>,

        #[command(flatten)]
        filters: SymbolFilters,
    },

    /// List dependencies, one GAV per line.
    Deps {
        /// GAV substring or glob.
        name: Option<String>,

        /// Exact Gradle classpath, such as :app:compileClasspath.
        #[arg(long)]
        classpath: Option<String>,

        /// Maximum results.
        #[arg(long, default_value_t = 20)]
        limit: usize,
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
            eprintln!("error: {error:#}");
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
        eprintln!("error: {error:#}");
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
            filters,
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
                offset: 0,
                dependency: filters.dependency.as_deref(),
                access_levels: &access,
                jars: None,
                package: None,
            };
            render(
                json,
                cli::find::run(project_dir, &query, filters.classpath.as_deref()),
                cli::render::find,
            )
        }
        Commands::Show {
            fqn,
            lines,
            filters,
        } => {
            let config = classpath_surfer::config::Config::load(project_dir)?;
            let options = cli::show::ShowOptions {
                fqn: &fqn,
                classpath: filters.classpath.as_deref(),
                dependency: filters.dependency.as_deref(),
                decompiler: config.decompiler,
                decompiler_jar: config.decompiler_jar.as_deref(),
                no_decompile: config.no_decompile,
                lines,
            };
            render(
                json,
                cli::show::run(project_dir, &options),
                cli::render::show,
            )
        }
        Commands::Deps {
            name,
            classpath,
            limit,
        } => render(
            json,
            cli::deps::run(project_dir, name.as_deref(), classpath.as_deref(), limit),
            cli::render::deps,
        ),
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
    let (start, end) = value
        .split_once(':')
        .ok_or_else(|| "expected START:END, for example 201:400".to_string())?;
    let start = start
        .parse::<usize>()
        .map_err(|_| "START must be a positive integer".to_string())?;
    let end = end
        .parse::<usize>()
        .map_err(|_| "END must be a positive integer".to_string())?;
    if start == 0 || end < start {
        return Err("expected 1 <= START <= END".to_string());
    }
    Ok((start, end))
}
