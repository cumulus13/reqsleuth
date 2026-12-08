//! Detection of Python environments and reading of the distributions installed in them.
//!
//! Versions are read straight from the `*.dist-info` / `*.egg-info` directories inside
//! `site-packages`, so no Python process is needed. That layout is shared by `pip`,
//! `uv`, `virtualenv`, `venv`, `poetry`, `pdm`, `pipenv` and `conda`.
//!
//! Besides versions, the metadata also tells which *import names* a distribution
//! provides (`top_level.txt` or `RECORD`), which gives an exact import → distribution
//! mapping for everything that is installed.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use rayon::prelude::*;

use crate::requirements::normalize_name;

/// Directory names that are checked for a virtual environment inside the project.
const PROJECT_ENV_NAMES: [&str; 4] = [".venv", "venv", "env", ".virtualenv"];

/// A distribution found in `site-packages`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledDist {
    /// Distribution name as written in its metadata (`PyYAML`).
    pub name: String,
    /// Installed version (`6.0.1`).
    pub version: String,
    /// Top-level import names provided by the distribution.
    pub top_levels: Vec<String>,
    /// Installed in editable/development mode.
    pub editable: bool,
}

/// All distributions of one (or several) `site-packages` directories.
#[derive(Debug, Default)]
pub struct Environment {
    dists: Vec<InstalledDist>,
    by_name: HashMap<String, usize>,
}

/// An environment found by [`detect_environment`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    /// Root directory of the environment.
    pub dir: PathBuf,
    /// Its `site-packages` directories.
    pub site_packages: Vec<PathBuf>,
    /// Where it was found (`VIRTUAL_ENV`, `CONDA_PREFIX`, `project directory`).
    pub origin: &'static str,
}

fn version_key(version: &str) -> Vec<u64> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse::<u64>().ok())
        .collect()
}

fn read_metadata_headers(path: &Path) -> Option<(String, String)> {
    let file = fs::File::open(path).ok()?;
    let mut name = None;
    let mut version = None;
    for line in BufReader::new(file).lines() {
        let Ok(line) = line else {
            break;
        };
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Name:") {
            name = Some(value.trim().to_string());
        } else if let Some(value) = line.strip_prefix("Version:") {
            version = Some(value.trim().to_string());
        }
        if name.is_some() && version.is_some() {
            break;
        }
    }
    Some((name?, version?))
}

fn top_levels_from_record(text: &str) -> Vec<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let path = line.split(',').next().unwrap_or("").trim_matches('"');
        if path.is_empty() || path.starts_with("..") {
            continue;
        }
        let (first, is_dir) = match path.split_once('/') {
            Some((first, _)) => (first, true),
            None => (path, false),
        };
        if first.ends_with(".dist-info")
            || first.ends_with(".data")
            || first.ends_with(".egg-info")
            || first == "__pycache__"
        {
            continue;
        }
        let name = if is_dir {
            first
        } else {
            if path.ends_with(".pth") {
                continue;
            }
            first.split('.').next().unwrap_or(first)
        };
        if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            out.insert(name.to_string());
        }
    }
    out.into_iter().collect()
}

fn read_top_levels(dist_dir: &Path) -> Vec<String> {
    if let Ok(text) = fs::read_to_string(dist_dir.join("top_level.txt")) {
        let names: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| line.split('/').next().unwrap_or(line).to_string())
            .collect();
        if !names.is_empty() {
            return names;
        }
    }
    match fs::read_to_string(dist_dir.join("RECORD")) {
        Ok(text) => top_levels_from_record(&text),
        Err(_) => Vec::new(),
    }
}

fn read_dist(path: &Path) -> Option<InstalledDist> {
    let file_name = path.file_name()?.to_str()?;
    let is_dist_info = file_name.ends_with(".dist-info");
    let is_egg_info = file_name.ends_with(".egg-info");
    if !is_dist_info && !is_egg_info {
        return None;
    }
    let metadata_path = if is_dist_info {
        path.join("METADATA")
    } else if path.is_dir() {
        path.join("PKG-INFO")
    } else {
        // Legacy distutils: a single `name-version.egg-info` file.
        path.to_path_buf()
    };
    let (name, version) = read_metadata_headers(&metadata_path)?;
    let top_levels = if path.is_dir() {
        read_top_levels(path)
    } else {
        Vec::new()
    };
    let editable = fs::read_to_string(path.join("direct_url.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|value| value.get("dir_info")?.get("editable")?.as_bool())
        .unwrap_or(false);
    Some(InstalledDist {
        name,
        version,
        top_levels,
        editable,
    })
}

/// Reads one `site-packages` directory; if a distribution appears twice
/// (stale metadata after an upgrade) the newer version wins.
fn load_dir(site_packages: &Path) -> Vec<InstalledDist> {
    let Ok(entries) = fs::read_dir(site_packages) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    paths.sort();
    let found: Vec<InstalledDist> = paths.par_iter().filter_map(|p| read_dist(p)).collect();

    let mut best: HashMap<String, InstalledDist> = HashMap::new();
    for dist in found {
        let key = normalize_name(&dist.name);
        let replace = match best.get(&key) {
            Some(existing) => version_key(&dist.version) > version_key(&existing.version),
            None => true,
        };
        if replace {
            best.insert(key, dist);
        }
    }
    let mut out: Vec<InstalledDist> = best.into_values().collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

impl Environment {
    /// Loads the given `site-packages` directories. For a distribution present in
    /// several of them, the first directory wins (like `sys.path` order).
    pub fn load(site_packages: &[PathBuf]) -> Self {
        let mut env = Environment::default();
        for dir in site_packages {
            for dist in load_dir(dir) {
                let key = normalize_name(&dist.name);
                if !env.by_name.contains_key(&key) {
                    env.by_name.insert(key, env.dists.len());
                    env.dists.push(dist);
                }
            }
        }
        env
    }

    /// Looks a distribution up by name (PEP 503 normalised).
    pub fn get(&self, name: &str) -> Option<&InstalledDist> {
        self.by_name
            .get(&normalize_name(name))
            .map(|&idx| &self.dists[idx])
    }

    /// Number of installed distributions.
    pub fn len(&self) -> usize {
        self.dists.len()
    }

    /// `true` when nothing is installed.
    pub fn is_empty(&self) -> bool {
        self.dists.is_empty()
    }

    /// `(import name, distribution)` pairs for import names that belong to exactly one
    /// installed distribution. Shared names (namespace packages such as `google`) are skipped.
    pub fn import_overrides(&self) -> Vec<(String, String)> {
        let mut owners: HashMap<&str, Vec<&str>> = HashMap::new();
        for dist in &self.dists {
            for top in &dist.top_levels {
                owners
                    .entry(top.as_str())
                    .or_default()
                    .push(dist.name.as_str());
            }
        }
        let mut out: Vec<(String, String)> = owners
            .into_iter()
            .filter(|(_, dists)| dists.len() == 1)
            .map(|(top, dists)| (top.to_string(), dists[0].to_string()))
            .collect();
        out.sort();
        out
    }
}

/// Finds the `site-packages` (or `dist-packages`) directories of an environment root.
///
/// Understands the POSIX layout (`lib/pythonX.Y/site-packages`, also `lib64`, PyPy) and
/// the Windows layout (`Lib/site-packages`).
pub fn site_packages_of(env_dir: &Path) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for rel in ["Lib/site-packages", "lib/site-packages"] {
        candidates.push(env_dir.join(rel));
    }
    for lib in ["lib", "lib64"] {
        let Ok(entries) = fs::read_dir(env_dir.join(lib)) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("python") || n.starts_with("pypy"))
            })
            .collect();
        versions.sort();
        for dir in versions {
            candidates.push(dir.join("site-packages"));
            candidates.push(dir.join("dist-packages"));
        }
    }

    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for candidate in candidates {
        if !candidate.is_dir() {
            continue;
        }
        let canonical = fs::canonicalize(&candidate).unwrap_or_else(|_| candidate.clone());
        if seen.insert(canonical) {
            found.push(candidate);
        }
    }
    found
}

fn looks_like_env(dir: &Path) -> bool {
    dir.is_dir()
        && (dir.join("pyvenv.cfg").is_file()
            || dir.join("conda-meta").is_dir()
            || dir.join("bin/activate").is_file()
            || dir.join("Scripts/activate.bat").is_file())
}

/// Finds the environment to read versions from.
///
/// Order: `VIRTUAL_ENV`, `CONDA_PREFIX`, then `.venv` / `venv` / `env` / `.virtualenv`
/// in each scanned root and its parent directories (up to the repository root).
pub fn detect_environment(
    roots: &[PathBuf],
    virtual_env: Option<PathBuf>,
    conda_prefix: Option<PathBuf>,
) -> Option<Detected> {
    let mut candidates: Vec<(PathBuf, &'static str)> = Vec::new();
    if let Some(dir) = virtual_env {
        candidates.push((dir, "VIRTUAL_ENV"));
    }
    if let Some(dir) = conda_prefix {
        candidates.push((dir, "CONDA_PREFIX"));
    }
    for root in roots {
        for ancestor in root.ancestors().take(6) {
            for name in PROJECT_ENV_NAMES {
                let dir = ancestor.join(name);
                if looks_like_env(&dir) {
                    candidates.push((dir, "project directory"));
                }
            }
            if ancestor.join(".git").exists() {
                break;
            }
        }
    }
    for (dir, origin) in candidates {
        let site_packages = site_packages_of(&dir);
        if !site_packages.is_empty() {
            return Some(Detected {
                dir,
                site_packages,
                origin,
            });
        }
    }
    None
}

const SITE_SCRIPT: &str = r#"
import json, site, sysconfig

paths = []
for key in ("purelib", "platlib"):
    p = sysconfig.get_paths().get(key)
    if p:
        paths.append(p)
try:
    paths.extend(site.getsitepackages())
except Exception:
    pass
try:
    paths.append(site.getusersitepackages())
except Exception:
    pass
seen = []
for p in paths:
    if p not in seen:
        seen.append(p)
print(json.dumps(seen))
"#;

/// Asks an interpreter for its `site-packages` directories (used by `--python`).
pub fn interpreter_site_packages(python: &str) -> Result<Vec<PathBuf>> {
    let output = Command::new(python)
        .arg("-c")
        .arg(SITE_SCRIPT)
        .output()
        .with_context(|| format!("cannot run Python interpreter '{python}'"))?;
    if !output.status.success() {
        bail!(
            "interpreter '{python}' failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let paths: Vec<String> =
        serde_json::from_slice(&output.stdout).context("unexpected output from the interpreter")?;
    Ok(paths
        .into_iter()
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, rel: &str, content: &str) {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn tmp() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("reqsleuth-")
            .tempdir()
            .unwrap()
    }

    const SP: &str = "lib/python3.12/site-packages";

    fn fake_env(root: &Path) -> PathBuf {
        let venv = root.join(".venv");
        write(&venv, "pyvenv.cfg", "home = /usr/bin\n");
        write(
            &venv,
            &format!("{SP}/PyYAML-6.0.1.dist-info/METADATA"),
            "Metadata-Version: 2.1\nName: PyYAML\nVersion: 6.0.1\n\nLong description\nVersion: 9.9.9\n",
        );
        write(
            &venv,
            &format!("{SP}/PyYAML-6.0.1.dist-info/top_level.txt"),
            "_yaml\nyaml\n",
        );
        write(
            &venv,
            &format!("{SP}/requests-2.31.0.dist-info/METADATA"),
            "Name: requests\nVersion: 2.31.0\n",
        );
        write(
            &venv,
            &format!("{SP}/requests-2.31.0.dist-info/RECORD"),
            "requests/__init__.py,sha256=abc,10\nrequests/__pycache__/x.pyc,,\nrequests-2.31.0.dist-info/METADATA,,\n../../../bin/normalizer,,\n",
        );
        write(
            &venv,
            &format!("{SP}/mypkg-0.1.dist-info/METADATA"),
            "Name: mypkg\nVersion: 0.1\n",
        );
        write(
            &venv,
            &format!("{SP}/mypkg-0.1.dist-info/direct_url.json"),
            r#"{"url":"file:///src","dir_info":{"editable":true}}"#,
        );
        venv
    }

    #[test]
    fn finds_posix_and_windows_layouts() {
        let t = tmp();
        let venv = fake_env(t.path());
        let found = site_packages_of(&venv);
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("site-packages"));

        let w = tmp();
        write(
            w.path(),
            "Lib/site-packages/x-1.0.dist-info/METADATA",
            "Name: x\nVersion: 1.0\n",
        );
        assert_eq!(site_packages_of(w.path()).len(), 1);
    }

    #[test]
    fn reads_versions_and_flags() {
        let t = tmp();
        let env = Environment::load(&site_packages_of(&fake_env(t.path())));
        assert_eq!(env.len(), 3);
        assert_eq!(env.get("pyyaml").unwrap().version, "6.0.1");
        assert_eq!(env.get("PyYAML").unwrap().name, "PyYAML");
        assert_eq!(env.get("requests").unwrap().version, "2.31.0");
        assert!(env.get("mypkg").unwrap().editable);
        assert!(!env.get("requests").unwrap().editable);
        assert!(env.get("nope").is_none());
    }

    #[test]
    fn import_names_come_from_top_level_or_record() {
        let t = tmp();
        let env = Environment::load(&site_packages_of(&fake_env(t.path())));
        let overrides = env.import_overrides();
        assert!(overrides.contains(&("yaml".to_string(), "PyYAML".to_string())));
        assert!(overrides.contains(&("requests".to_string(), "requests".to_string())));
        assert_eq!(
            top_levels_from_record("foo/__init__.py,,\nbar.py,,\nbaz.cpython-312-x86_64-linux-gnu.so,,\nx.pth,,\nfoo-1.0.dist-info/RECORD,,\n"),
            ["bar", "baz", "foo"]
        );
    }

    #[test]
    fn shared_top_levels_are_not_used_for_mapping() {
        let t = tmp();
        let sp = t.path().join("site-packages");
        write(&sp, "a-1.0.dist-info/METADATA", "Name: a\nVersion: 1.0\n");
        write(&sp, "a-1.0.dist-info/top_level.txt", "shared\n");
        write(&sp, "b-1.0.dist-info/METADATA", "Name: b\nVersion: 1.0\n");
        write(&sp, "b-1.0.dist-info/top_level.txt", "shared\nonly_b\n");
        let overrides = Environment::load(&[sp]).import_overrides();
        assert_eq!(overrides, [("only_b".to_string(), "b".to_string())]);
    }

    #[test]
    fn newer_metadata_wins_inside_one_directory() {
        let t = tmp();
        let sp = t.path().join("site-packages");
        write(
            &sp,
            "foo-1.0.dist-info/METADATA",
            "Name: foo\nVersion: 1.0\n",
        );
        write(
            &sp,
            "foo-10.0.dist-info/METADATA",
            "Name: foo\nVersion: 10.0\n",
        );
        write(
            &sp,
            "foo-9.0.dist-info/METADATA",
            "Name: foo\nVersion: 9.0\n",
        );
        assert_eq!(Environment::load(&[sp]).get("foo").unwrap().version, "10.0");
    }

    #[test]
    fn first_site_packages_wins() {
        let t = tmp();
        let a = t.path().join("a");
        let b = t.path().join("b");
        write(
            &a,
            "foo-1.0.dist-info/METADATA",
            "Name: foo\nVersion: 1.0\n",
        );
        write(
            &b,
            "foo-2.0.dist-info/METADATA",
            "Name: foo\nVersion: 2.0\n",
        );
        assert_eq!(
            Environment::load(&[a, b]).get("foo").unwrap().version,
            "1.0"
        );
    }

    #[test]
    fn detects_project_environment_and_env_vars() {
        let t = tmp();
        let venv = fake_env(t.path());
        let found = detect_environment(&[t.path().to_path_buf()], None, None).unwrap();
        assert_eq!(found.origin, "project directory");
        assert_eq!(found.dir, venv);

        let found =
            detect_environment(&[t.path().to_path_buf()], Some(venv.clone()), None).unwrap();
        assert_eq!(found.origin, "VIRTUAL_ENV");

        let empty = tmp();
        assert!(
            detect_environment(&[empty.path().to_path_buf()], None, None)
                .map(|d| d.origin != "project directory")
                .unwrap_or(true)
        );
    }

    #[test]
    fn version_ordering_is_numeric() {
        assert!(version_key("10.0") > version_key("9.9"));
        assert!(version_key("1.2.3") > version_key("1.2"));
    }
}
