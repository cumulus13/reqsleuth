//! Version specifier formatting for `--pin`.
//!
//! The versions themselves come from [`crate::venv::Environment`].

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

/// Default interpreter command for the current platform.
pub fn default_python() -> &'static str {
    if cfg!(windows) {
        "python"
    } else {
        "python3"
    }
}

/// Formats the version specifier appended to a distribution name.
///
/// Local version labels (`2.1.0+cu118`) are dropped because they cannot be installed
/// from PyPI.
pub fn format_spec(mode: PinMode, version: &str) -> String {
    let version = version.split('+').next().unwrap_or(version);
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

    #[test]
    fn local_version_labels_are_dropped() {
        assert_eq!(format_spec(PinMode::Exact, "2.1.0+cu118"), "==2.1.0");
    }
}
