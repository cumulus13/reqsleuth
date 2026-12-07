//! Project configuration (`.reqsleuth.toml`, `reqsleuth.toml` or the
//! `[tool.reqsleuth]` table of `pyproject.toml`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

/// File names searched (in order) in the first scanned directory.
pub const CONFIG_FILE_NAMES: &[&str] = &[".reqsleuth.toml", "reqsleuth.toml"];

/// Settings that can be stored in a configuration file.
///
/// List-valued settings are *merged* with command-line values; scalar values
/// from the command line take precedence.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct Config {
    /// Gitignore-style globs of paths to skip.
    pub exclude: Vec<String>,
    /// Import or distribution names that must never be written to the output.
    pub ignore: Vec<String>,
    /// Extra source roots used for local-module detection (e.g. `lib`).
    pub src: Vec<PathBuf>,
    /// Extra `import name -> distribution` mappings.
    pub map: BTreeMap<String, String>,
    /// Extra module names to treat as standard library.
    pub stdlib: Vec<String>,
    /// Drop imports that only occur under `if TYPE_CHECKING:`.
    pub skip_type_checking: Option<bool>,
    /// Detect `__import__("x")` / `import_module("x")` (default: true).
    pub dynamic: Option<bool>,
    /// Also scan Jupyter notebooks.
    pub notebooks: Option<bool>,
    /// Default output file.
    pub output: Option<PathBuf>,
}

impl Config {
    /// Parses configuration from TOML text.
    pub fn parse(text: &str) -> Result<Self> {
        toml::from_str(text).context("invalid reqsleuth configuration")
    }

    /// Loads a configuration file.
    ///
    /// Returns `Ok(None)` for a `pyproject.toml` without a `[tool.reqsleuth]`
    /// table.
    pub fn load_file(path: &Path) -> Result<Option<Self>> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("cannot read '{}'", path.display()))?;
        let is_pyproject = path.file_name().and_then(|n| n.to_str()) == Some("pyproject.toml");
        if is_pyproject {
            let value: toml::Value = toml::from_str(&text)
                .with_context(|| format!("invalid TOML in '{}'", path.display()))?;
            match value.get("tool").and_then(|t| t.get("reqsleuth")) {
                Some(section) => {
                    let cfg = section
                        .clone()
                        .try_into::<Config>()
                        .with_context(|| format!("invalid [tool.reqsleuth] in '{}'", path.display()))?;
                    Ok(Some(cfg))
                }
                None => Ok(None),
            }
        } else {
            let cfg = Self::parse(&text)
                .with_context(|| format!("while reading '{}'", path.display()))?;
            Ok(Some(cfg))
        }
    }

    /// Looks for a configuration file inside `dir`.
    pub fn discover(dir: &Path) -> Result<Option<(PathBuf, Self)>> {
        let names = CONFIG_FILE_NAMES
            .iter()
            .copied()
            .chain(std::iter::once("pyproject.toml"));
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                if let Some(cfg) = Self::load_file(&candidate)? {
                    return Ok(Some((candidate, cfg)));
                }
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_config() {
        let cfg = Config::parse(
            r#"
            exclude = ["tests", "docs/**"]
            ignore = ["setuptools"]
            src = ["lib"]
            stdlib = ["my_builtin"]
            skip-type-checking = true
            dynamic = false
            output = "reqs/prod.txt"

            [map]
            yaml = "ruamel.yaml"
            "#,
        )
        .unwrap();
        assert_eq!(cfg.exclude, ["tests", "docs/**"]);
        assert_eq!(cfg.skip_type_checking, Some(true));
        assert_eq!(cfg.dynamic, Some(false));
        assert_eq!(cfg.map["yaml"], "ruamel.yaml");
    }

    #[test]
    fn rejects_unknown_keys() {
        assert!(Config::parse("bogus = 1").is_err());
    }
}
