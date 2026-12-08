//! Command-line interface definition.

use std::path::PathBuf;

use clap::{ArgAction, Parser, ValueEnum};
use clap_color_help::default_styles;

use crate::versions::PinMode;

/// Output format of the generated dependency list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    /// Classic `requirements.txt` (default).
    Requirements,
    /// Full machine-readable report (external, stdlib and local modules).
    Json,
    /// A `dependencies = [...]` array for `pyproject.toml`.
    Pyproject,
}

/// Scan Python code and generate a requirements file from third-party imports.
#[derive(Debug, Parser)]
#[command(
    name = "reqsleuth",
    version,
    styles = default_styles(),
    about = "Detect third-party Python imports and generate requirements.txt",
    long_about = "reqsleuth scans Python files (recursively), classifies every import as \
standard library (built-in), local or third-party, and writes the third-party \
distributions to requirements.txt (or any file given with -o).\n\n\
It needs no Python interpreter: imports are extracted with a fast, \
error-tolerant lexer. Use --pin to add the versions installed in your virtual \
environment (uv, pip, virtualenv, poetry, conda); they are read from site-packages.",
    after_help = "EXAMPLES:\n  \
reqsleuth                          Scan ., write ./requirements.txt\n  \
reqsleuth src tests -o reqs.txt    Scan two directories, custom output\n  \
reqsleuth -o -                     Print to stdout\n  \
reqsleuth --report -o /dev/null    Only show the classification report\n  \
reqsleuth --check                  CI mode: fail if requirements.txt misses imports\n  \
reqsleuth --pin exact            Pin versions found in .venv / $VIRTUAL_ENV\n  \
reqsleuth --pin compatible --venv ~/.venvs/app --require-installed\n  \
reqsleuth -f json -o -             Machine-readable output\n\n\
Exit codes: 0 success, 1 --check found problems, 2 error."
)]
pub struct Cli {
    /// Files or directories to scan.
    #[arg(value_name = "PATH", default_value = ".")]
    pub paths: Vec<PathBuf>,

    /// Output file ('-' for stdout) [default: requirements.txt; stdout for non-requirements formats].
    #[arg(short, long, value_name = "FILE")]
    pub output: Option<PathBuf>,

    /// Output format.
    #[arg(short, long, value_enum, default_value_t = Format::Requirements)]
    pub format: Format,

    /// Gitignore-style glob of paths to skip (repeatable).
    #[arg(short, long, value_name = "GLOB")]
    pub exclude: Vec<String>,

    /// Import or distribution name to leave out of the result (repeatable).
    #[arg(short, long, value_name = "NAME")]
    pub ignore: Vec<String>,

    /// Extra source root used to recognise local modules (repeatable).
    #[arg(short, long, value_name = "DIR")]
    pub src: Vec<PathBuf>,

    /// Custom mapping from import name to distribution (repeatable).
    #[arg(short, long, value_name = "IMPORT=DIST")]
    pub map: Vec<String>,

    /// Extra module name to treat as standard library (repeatable).
    #[arg(long, value_name = "NAME")]
    pub stdlib: Vec<String>,

    /// Ignore imports that only occur under `if TYPE_CHECKING:`.
    #[arg(long)]
    pub skip_type_checking: bool,

    /// Do not detect `__import__("x")` / `import_module("x")` calls.
    #[arg(long)]
    pub no_dynamic: bool,

    /// Also scan Jupyter notebooks (*.ipynb).
    #[arg(long)]
    pub notebooks: bool,

    /// Do not honour .gitignore / .ignore files.
    #[arg(long)]
    pub no_gitignore: bool,

    /// Descend into hidden directories.
    #[arg(long)]
    pub hidden: bool,

    /// Follow symbolic links.
    #[arg(long)]
    pub follow_links: bool,

    /// Skip files larger than this many bytes.
    #[arg(long, value_name = "BYTES", default_value_t = 5_242_880)]
    pub max_file_size: u64,

    /// Number of worker threads (0 = automatic).
    #[arg(short, long, value_name = "N", default_value_t = 0)]
    pub jobs: usize,

    /// Add version specifiers taken from the installed packages (see --venv).
    #[arg(long, value_enum, default_value_t = PinMode::Off)]
    pub pin: PinMode,

    /// Virtual environment to read versions from (uv, pip, virtualenv, poetry, conda, ...).
    /// Default: $VIRTUAL_ENV, $CONDA_PREFIX, then .venv/venv/env next to the project.
    #[arg(long, value_name = "DIR")]
    pub venv: Option<PathBuf>,

    /// site-packages directory to read versions from (repeatable).
    #[arg(long, value_name = "DIR")]
    pub site_packages: Vec<PathBuf>,

    /// Ask this Python interpreter for its site-packages instead of detecting an environment.
    #[arg(long, value_name = "PATH")]
    pub python: Option<String>,

    /// Fail when a detected package is not installed in the selected environment.
    #[arg(long)]
    pub require_installed: bool,

    /// Keep the existing specifiers of packages already listed in the output file.
    #[arg(long)]
    pub preserve: bool,

    /// Append a comment (import names, file count, flags) to each requirement.
    #[arg(long)]
    pub annotate: bool,

    /// Do not write the "Generated by" header comment.
    #[arg(long)]
    pub no_header: bool,

    /// Do not write anything; exit with 1 if the output file misses detected packages.
    #[arg(long)]
    pub check: bool,

    /// With --check, also fail when the file lists packages that are never imported.
    #[arg(long, requires = "check")]
    pub strict: bool,

    /// Print a classification report (external / built-in / local) to stderr.
    #[arg(long)]
    pub report: bool,

    /// Use this configuration file instead of searching for one.
    #[arg(long, value_name = "FILE", conflicts_with = "no_config")]
    pub config: Option<PathBuf>,

    /// Do not read any configuration file.
    #[arg(long)]
    pub no_config: bool,

    /// Print shell completions and exit.
    #[arg(long, value_name = "SHELL")]
    pub completions: Option<clap_complete::Shell>,

    /// Increase verbosity (-v, -vv).
    #[arg(short, long, action = ArgAction::Count)]
    pub verbose: u8,

    /// Suppress all non-error output.
    #[arg(short, long, conflicts_with = "verbose")]
    pub quiet: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn defaults() {
        let cli = Cli::parse_from(["reqsleuth"]);
        assert_eq!(cli.paths, [PathBuf::from(".")]);
        assert_eq!(cli.format, Format::Requirements);
        assert_eq!(cli.pin, PinMode::Off);
        assert!(cli.output.is_none());
    }

    #[test]
    fn strict_requires_check() {
        assert!(Cli::try_parse_from(["reqsleuth", "--strict"]).is_err());
        assert!(Cli::try_parse_from(["reqsleuth", "--check", "--strict"]).is_ok());
    }
}
