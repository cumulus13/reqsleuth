//! Orchestration: wires configuration, discovery, parsing, analysis and output together.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::CommandFactory;

use crate::analyze::{analyze, AnalyzeOptions};
use crate::cli::{Cli, Format};
use crate::config::Config;
use crate::mapping::DistMap;
use crate::output;
use crate::parser::ExtractOptions;
use crate::requirements::{normalize_name, parse_requirements};
use crate::scan::{self, ScanOptions};
use crate::venv::{self, Environment};
use crate::versions::{self, PinMode};
use clap_version_flag::colorful_version;

struct Ui {
    quiet: bool,
    verbose: u8,
}

impl Ui {
    fn info(&self, msg: impl AsRef<str>) {
        if !self.quiet {
            eprintln!("{}", msg.as_ref());
        }
    }

    fn warn(&self, msg: impl AsRef<str>) {
        if !self.quiet {
            eprintln!("warning: {}", msg.as_ref());
        }
    }

    fn debug(&self, msg: impl AsRef<str>) {
        if !self.quiet && self.verbose >= 1 {
            eprintln!("{}", msg.as_ref());
        }
    }

    fn trace(&self, msg: impl AsRef<str>) {
        if !self.quiet && self.verbose >= 2 {
            eprintln!("{}", msg.as_ref());
        }
    }
}

fn load_config(cli: &Cli) -> Result<Config> {
    if cli.no_config {
        return Ok(Config::default());
    }
    if let Some(path) = &cli.config {
        return Ok(Config::load_file(path)?.unwrap_or_default());
    }
    let first = &cli.paths[0];
    let start: PathBuf = if first.is_dir() {
        first.clone()
    } else {
        first
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    };
    Ok(Config::discover(&start)?
        .map(|(_, config)| config)
        .unwrap_or_default())
}

/// Builds the import → distribution map. Later sources override earlier ones:
/// built-in table, installed packages, configuration file, `--map`.
fn build_map(config: &Config, cli: &Cli, installed: &[(String, String)]) -> Result<DistMap> {
    let mut map = DistMap::builtin();
    for (import, dist) in installed {
        map.insert(import.as_str(), dist.as_str());
    }
    for (import, dist) in &config.map {
        map.insert(import.trim(), dist.trim());
    }
    for item in &cli.map {
        let (import, dist) = item
            .split_once('=')
            .with_context(|| format!("invalid --map value '{item}', expected IMPORT=DIST"))?;
        if import.trim().is_empty() || dist.trim().is_empty() {
            bail!("invalid --map value '{item}', expected IMPORT=DIST");
        }
        map.insert(import.trim(), dist.trim());
    }
    Ok(map)
}

fn non_empty_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Selects the Python environment: explicit `--site-packages`/`--venv`, then `--python`,
/// then `$VIRTUAL_ENV`, `$CONDA_PREFIX` and `.venv`-like folders, finally `python3`.
fn load_environment(cli: &Cli, roots: &[PathBuf]) -> Result<(Environment, String)> {
    if cli.venv.is_some() || !cli.site_packages.is_empty() {
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(venv_dir) = &cli.venv {
            let found = venv::site_packages_of(venv_dir);
            if found.is_empty() {
                bail!(
                    "no site-packages directory found in '{}' (is it a virtual environment?)",
                    venv_dir.display()
                );
            }
            dirs.extend(found);
        }
        for dir in &cli.site_packages {
            if !dir.is_dir() {
                bail!("site-packages directory '{}' does not exist", dir.display());
            }
            dirs.push(dir.clone());
        }
        let description = format!(
            "{} site-packages path(s) given on the command line",
            dirs.len()
        );
        return Ok((Environment::load(&dirs), description));
    }

    if let Some(python) = &cli.python {
        let dirs = venv::interpreter_site_packages(python)?;
        if dirs.is_empty() {
            bail!("interpreter '{python}' reported no site-packages directory");
        }
        return Ok((Environment::load(&dirs), format!("interpreter {python}")));
    }

    if let Some(found) = venv::detect_environment(
        roots,
        non_empty_path("VIRTUAL_ENV"),
        non_empty_path("CONDA_PREFIX"),
    ) {
        let description = format!("{} (from {})", found.dir.display(), found.origin);
        return Ok((Environment::load(&found.site_packages), description));
    }

    let python = versions::default_python();
    match venv::interpreter_site_packages(python) {
        Ok(dirs) if !dirs.is_empty() => {
            Ok((Environment::load(&dirs), format!("interpreter {python}")))
        }
        _ => bail!(
            "no Python environment found; activate a virtualenv or pass --venv DIR, \
             --site-packages DIR or --python PATH"
        ),
    }
}

/// Runs the CLI and returns the process exit code.
pub fn run(cli: Cli) -> Result<ExitCode> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 2 && (args[1] == "-V" || args[1] == "--version") {
        let version = colorful_version!();
        version.print_and_exit();
    }
    if let Some(shell) = cli.completions {
        let mut command = Cli::command();
        clap_complete::generate(shell, &mut command, "reqsleuth", &mut std::io::stdout());
        return Ok(ExitCode::SUCCESS);
    }

    let ui = Ui {
        quiet: cli.quiet,
        verbose: cli.verbose,
    };
    if cli.jobs > 0 {
        // Fails only if a global pool already exists, which is harmless here.
        let _ = rayon::ThreadPoolBuilder::new()
            .num_threads(cli.jobs)
            .build_global();
    }

    let config = load_config(&cli)?;
    let dynamic = !cli.no_dynamic && config.dynamic.unwrap_or(true);
    let notebooks = cli.notebooks || config.notebooks.unwrap_or(false);
    let skip_type_checking = cli.skip_type_checking || config.skip_type_checking.unwrap_or(false);

    let output_path: PathBuf = match (
        cli.output.clone().or_else(|| config.output.clone()),
        cli.format,
    ) {
        (Some(path), _) => path,
        (None, Format::Requirements) => PathBuf::from("requirements.txt"),
        (None, _) => PathBuf::from("-"),
    };
    let to_stdout = output_path.to_str() == Some("-");

    // ---- discovery ----------------------------------------------------------------------
    let mut exclude = config.exclude.clone();
    exclude.extend(cli.exclude.iter().cloned());
    let discovery = scan::discover(&ScanOptions {
        paths: cli.paths.clone(),
        exclude,
        respect_gitignore: !cli.no_gitignore,
        include_hidden: cli.hidden,
        follow_links: cli.follow_links,
        max_file_size: cli.max_file_size,
        notebooks,
    })?;
    ui.debug(format!(
        "Found {} Python source file(s)",
        discovery.files.len()
    ));
    if discovery.files.is_empty() {
        ui.warn("no Python files found");
    }

    // ---- parsing --------------------------------------------------------------------------
    let reports = scan::parse_files(&discovery.files, ExtractOptions { dynamic });
    for report in &reports {
        ui.trace(format!(
            "  {} ({} import(s))",
            report.file.path.display(),
            report.imports.len()
        ));
    }

    // ---- installed environment (versions + exact import names) ---------------------------
    let explicit_env = cli.venv.is_some() || !cli.site_packages.is_empty();
    let want_env = explicit_env || (cli.pin != PinMode::Off && !cli.check);
    let environment: Option<Environment> = if want_env {
        let (environment, description) = load_environment(&cli, &discovery.roots)?;
        ui.info(format!(
            "Using Python environment: {description} ({} installed distribution(s))",
            environment.len()
        ));
        if environment.is_empty() {
            ui.warn("the selected environment has no installed distributions");
        }
        Some(environment)
    } else {
        None
    };
    let installed_overrides = environment
        .as_ref()
        .map(Environment::import_overrides)
        .unwrap_or_default();

    // ---- analysis -------------------------------------------------------------------------
    let mut src_roots = Vec::new();
    for dir in config.src.iter().chain(cli.src.iter()) {
        match fs::canonicalize(dir) {
            Ok(path) => src_roots.push(path),
            Err(_) => ui.warn(format!(
                "source root '{}' does not exist, ignored",
                dir.display()
            )),
        }
    }
    let cwd =
        fs::canonicalize(std::env::current_dir().context("cannot determine working directory")?)
            .context("cannot resolve working directory")?;

    let analyze_options = AnalyzeOptions {
        ignore: cli
            .ignore
            .iter()
            .chain(config.ignore.iter())
            .map(|name| normalize_name(name))
            .collect(),
        skip_type_checking,
        extra_stdlib: cli
            .stdlib
            .iter()
            .chain(config.stdlib.iter())
            .cloned()
            .collect::<HashSet<String>>(),
        src_roots,
        map: build_map(&config, &cli, &installed_overrides)?,
        cwd,
    };
    let mut analysis = analyze(&discovery.roots, &reports, &analyze_options);
    analysis.warnings.extend(discovery.warnings.iter().cloned());
    for warning in &analysis.warnings {
        ui.warn(warning);
    }

    // ---- check mode -----------------------------------------------------------------------
    if cli.check {
        if to_stdout {
            bail!("--check needs a requirements file; use -o FILE instead of '-'");
        }
        let text = fs::read_to_string(&output_path)
            .with_context(|| format!("cannot read '{}'", output_path.display()))?;
        let result = output::check(&parse_requirements(&text), &analysis);
        for name in &result.missing {
            ui.info(format!("missing : {name}"));
        }
        for name in &result.extra {
            ui.info(format!("unused  : {name}"));
        }
        let failed = !result.missing.is_empty() || (cli.strict && !result.extra.is_empty());
        if failed {
            ui.info(format!(
                "{} is out of date ({} missing, {} unused)",
                output_path.display(),
                result.missing.len(),
                result.extra.len()
            ));
            return Ok(ExitCode::from(1));
        }
        ui.info(format!("{} is up to date", output_path.display()));
        return Ok(ExitCode::SUCCESS);
    }

    // ---- versions -------------------------------------------------------------------------
    let mut specs: HashMap<String, String> = HashMap::new();
    if let Some(environment) = &environment {
        let mut missing: Vec<String> = Vec::new();
        for (key, dep) in analysis.external.iter_mut() {
            match environment.get(&dep.name) {
                Some(dist) => {
                    dep.installed_version = Some(dist.version.clone());
                    if cli.pin == PinMode::Off {
                        continue;
                    }
                    if dist.editable {
                        ui.debug(format!(
                            "{} is installed in editable mode; left unpinned",
                            dep.name
                        ));
                        continue;
                    }
                    specs.insert(
                        key.clone(),
                        format!(
                            "{}{}",
                            dep.name,
                            versions::format_spec(cli.pin, &dist.version)
                        ),
                    );
                }
                None => missing.push(dep.name.clone()),
            }
        }
        if !missing.is_empty() && (cli.pin != PinMode::Off || cli.require_installed) {
            for name in &missing {
                ui.warn(format!(
                    "{name} is not installed in the selected environment; left unpinned"
                ));
            }
            if cli.require_installed {
                bail!(
                    "{} package(s) are not installed in the selected environment: {}",
                    missing.len(),
                    missing.join(", ")
                );
            }
        }
    }

    if cli.preserve && !to_stdout && output_path.is_file() {
        let text = fs::read_to_string(&output_path)
            .with_context(|| format!("cannot read '{}'", output_path.display()))?;
        for requirement in parse_requirements(&text) {
            if analysis.external.contains_key(&requirement.normalized) {
                specs.insert(requirement.normalized.clone(), requirement.spec.clone());
            }
        }
    }

    // ---- output ---------------------------------------------------------------------------
    let entries = output::build_entries(&analysis, &specs, cli.annotate);
    let content = match cli.format {
        Format::Requirements => output::render_requirements(&entries, !cli.no_header),
        Format::Pyproject => output::render_pyproject(&entries),
        Format::Json => output::render_json(&analysis, &entries)?,
    };

    if to_stdout {
        let mut stdout = std::io::stdout().lock();
        let written = stdout
            .write_all(content.as_bytes())
            .and_then(|_| stdout.flush());
        match written {
            Ok(()) => {}
            // `reqsleuth -o - | head` closes the pipe early; that is not a failure.
            Err(err) if err.kind() == std::io::ErrorKind::BrokenPipe => {
                return Ok(ExitCode::SUCCESS);
            }
            Err(err) => {
                return Err(anyhow::Error::new(err).context("cannot write to stdout"));
            }
        }
    } else {
        output::write_atomic(&output_path, &content)?;
    }

    ui.info(format!(
        "reqsleuth: scanned {} file(s): {} third-party, {} standard-library, {} local module(s){}",
        analysis.files_scanned,
        analysis.external.len(),
        analysis.stdlib.len(),
        analysis.local.len(),
        if to_stdout {
            String::new()
        } else {
            format!(" -> {}", output_path.display())
        }
    ));
    if cli.report {
        eprint!("\n{}", output::render_report(&analysis));
    }
    Ok(ExitCode::SUCCESS)
}
