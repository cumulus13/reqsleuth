//! Helpers for working with `requirements.txt` content.

/// One requirement line found in an existing requirements file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requirement {
    /// Name as written (`Flask`).
    pub name: String,
    /// PEP 503 normalised name (`flask`).
    pub normalized: String,
    /// The full requirement text without trailing comments.
    pub spec: String,
}

/// Normalises a distribution name following PEP 503 (lowercase, runs of
/// `-`, `_` and `.` collapse to a single `-`).
pub fn normalize_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut previous_separator = false;
    for ch in name.chars() {
        if matches!(ch, '-' | '_' | '.') {
            if !previous_separator {
                out.push('-');
            }
            previous_separator = true;
        } else {
            out.extend(ch.to_lowercase());
            previous_separator = false;
        }
    }
    out
}

fn find_comment(line: &str) -> Option<usize> {
    line.char_indices()
        .find(|&(idx, ch)| ch == '#' && (idx == 0 || line[..idx].ends_with(char::is_whitespace)))
        .map(|(idx, _)| idx)
}

/// Parses the requirement lines of a requirements file.
///
/// Options (`-r`, `-e`, `--index-url`, …), URLs, local paths and comments are
/// skipped; extras and environment markers are preserved in `spec`.
pub fn parse_requirements(text: &str) -> Vec<Requirement> {
    let mut found = Vec::new();
    for raw in text.lines() {
        let mut line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('-') {
            continue;
        }
        if let Some(pos) = find_comment(line) {
            line = line[..pos].trim_end();
        }
        let first_token = line.split_whitespace().next().unwrap_or("");
        if first_token.contains("://") || first_token.starts_with("git+") {
            continue;
        }
        let name: String = line
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            .collect();
        if !name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        {
            continue;
        }
        found.push(Requirement {
            normalized: normalize_name(&name),
            name,
            spec: line.to_string(),
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_names() {
        assert_eq!(normalize_name("Flask_SQLAlchemy"), "flask-sqlalchemy");
        assert_eq!(normalize_name("ruamel.yaml"), "ruamel-yaml");
        assert_eq!(normalize_name("A--B__C"), "a-b-c");
    }

    #[test]
    fn parses_typical_file() {
        let text = "# header\nrequests>=2.0  # http\nPyYAML==6.0\n-r other.txt\n\
                    Flask[async]~=2.0; python_version > '3.8'\n\
                    git+https://github.com/x/y.git#egg=y\n./local\n";
        let reqs = parse_requirements(text);
        let names: Vec<&str> = reqs.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["requests", "PyYAML", "Flask"]);
        assert_eq!(reqs[0].spec, "requests>=2.0");
        assert_eq!(reqs[2].normalized, "flask");
    }

    #[test]
    fn handles_direct_reference() {
        let reqs = parse_requirements("pkg @ https://example.com/pkg.whl\n");
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].normalized, "pkg");
    }
}
