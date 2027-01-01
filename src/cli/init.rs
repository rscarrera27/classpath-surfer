use std::path::Path;

use anyhow::Result;

use crate::cli::refresh;
use crate::config::Config;
use crate::error::CliError;
use crate::gradle::init_script;
use crate::model::InitOutput;

/// Initialize classpath-surfer in the given project directory.
///
/// Creates the `.classpath-surfer/` directory, writes a default `config.json`,
/// installs the Gradle init script into `.classpath-surfer/`, appends
/// `.classpath-surfer/` to `.gitignore`, and runs an initial refresh.
/// Returns a summary of actions performed.
pub fn run(project_dir: &Path) -> Result<InitOutput> {
    let mut output = install(project_dir)?;
    eprintln!("Running initial refresh...");
    let config = Config::load(project_dir)?;
    let refresh = refresh::run(
        project_dir,
        &config.configurations,
        false,
        config.gradle_timeout.unwrap_or(300),
    )?;
    output.actions.push(format!(
        "Initial refresh: {} mode, {} dependencies, {} symbols",
        refresh.mode, refresh.dependencies_processed, refresh.symbols_indexed
    ));
    Ok(output)
}

/// Install project files without invoking Gradle.
pub fn install(project_dir: &Path) -> Result<InitOutput> {
    let mut actions = Vec::new();

    // 1. Create .classpath-surfer directory
    let surfer_dir = project_dir.join(".classpath-surfer");
    std::fs::create_dir_all(&surfer_dir).map_err(|e| {
        CliError::general(
            "INIT_FAILED",
            format!("Failed to create .classpath-surfer directory: {e}"),
        )
    })?;
    eprintln!("Created {}", surfer_dir.display());
    actions.push(format!("Created {}", surfer_dir.display()));

    // 2. Write default config
    if !surfer_dir.join("config.json").exists() {
        Config::default().save(project_dir)?;
        eprintln!("Wrote config.json");
        actions.push("Wrote config.json".to_string());
    }

    // 3. Only load the script via --init-script during export.
    let init_script_path = surfer_dir.join("init-script.gradle");
    std::fs::write(&init_script_path, init_script::INIT_SCRIPT).map_err(|e| {
        CliError::general(
            "INIT_FAILED",
            format!("Failed to write Gradle init script: {e}"),
        )
    })?;
    eprintln!(
        "Installed Gradle init script: {}",
        init_script_path.display()
    );
    actions.push(format!(
        "Installed Gradle init script: {}",
        init_script_path.display()
    ));

    // 4. Update .gitignore
    update_gitignore(project_dir)?;
    actions.push("Updated .gitignore".to_string());

    Ok(InitOutput { actions })
}

fn update_gitignore(project_dir: &Path) -> Result<()> {
    let gitignore_path = project_dir.join(".gitignore");
    let entry = ".classpath-surfer/";

    if gitignore_path.exists() {
        let content = std::fs::read_to_string(&gitignore_path)?;
        if content.lines().any(|line| line.trim() == entry) {
            return Ok(()); // already present
        }
        let mut new_content = content;
        if !new_content.ends_with('\n') {
            new_content.push('\n');
        }
        new_content.push_str(entry);
        new_content.push('\n');
        std::fs::write(&gitignore_path, new_content)?;
    } else {
        std::fs::write(&gitignore_path, format!("{entry}\n"))?;
    }

    eprintln!("Updated .gitignore");
    Ok(())
}
