//! Optional version pinning based on the packages installed for a Python interpreter.
//!
//! The interpreter is only started when `--pin` is used. A tiny script reads the
//! distribution names from stdin and answers with `importlib.metadata` versions.

use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};
use clap::ValueEnum;

/// How versions are written to the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PinMode {
    /// Do not add version specifiers (default).
    Off,
    /// `name==1.2.3`
    Exact,
    /// `name>=1.2.3`
    Min,
    /// `name~=1.2` (compatible release)
    Compatible,
}

const SCRIPT: &str = r#"
import sys, json
from importlib import metadata

names = json.load(sys.stdin)
out = {}
for n in names:
    try:
        out[n] = metadata.version(n)
    except Exception:
        out[n] = None
print(json.dumps(out))
"#;

/// Default interpreter command for the current platform.
pub fn default_python() -> &'static str {
    if cfg!(windows) {
        "python"
    } else {
        "python3"
    }
}

/// Formats the version specifier appended to a distribution name.
pub fn format_spec(mode: PinMode, version: &str) -> String {
    match mode {
        PinMode::Off => String::new(),
        PinMode::Exact => format!("=={version}"),
        PinMode::Min => format!(">={version}"),
        PinMode::Compatible => {
            let numeric: Vec<&str> = version
                .split('.')
                .take_while(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
                .collect();
            if numeric.len() >= 2 {
                format!("~={}.{}", numeric[0], numeric[1])
            } else {
                format!(">={version}")
            }
        }
    }
}

/// Asks `python` for the installed version of each distribution in `names`.
///
/// Distributions that are not installed map to `None`.
pub fn installed_versions(
    python: &str,
    names: &[String],
) -> Result<HashMap<String, Option<String>>> {
    let mut child = Command::new(python)
        .arg("-c")
        .arg(SCRIPT)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("cannot run Python interpreter '{python}'"))?;

    {
        let mut stdin = child
            .stdin
            .take()
            .context("cannot open the interpreter's stdin")?;
        let payload = serde_json::to_string(names).context("cannot encode package names")?;
        stdin
            .write_all(payload.as_bytes())
            .context("cannot send package names to the interpreter")?;
    }

    let output = child
        .wait_with_output()
        .context("failed while waiting for the interpreter")?;
    if !output.status.success() {
        bail!(
            "interpreter '{python}' failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    serde_json::from_slice(&output.stdout).context("unexpected output from the interpreter")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_specs() {
        assert_eq!(format_spec(PinMode::Off, "1.2.3"), "");
        assert_eq!(format_spec(PinMode::Exact, "1.2.3"), "==1.2.3");
        assert_eq!(format_spec(PinMode::Min, "1.2.3"), ">=1.2.3");
        assert_eq!(format_spec(PinMode::Compatible, "1.2.3"), "~=1.2");
        assert_eq!(format_spec(PinMode::Compatible, "2.0rc1"), ">=2.0rc1");
        assert_eq!(format_spec(PinMode::Compatible, "7"), ">=7");
    }
}
