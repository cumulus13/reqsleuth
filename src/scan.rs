//! File discovery and parallel parsing.
//!
//! Discovery honours `.gitignore` files, skips hidden directories, virtual
//! environments (detected through `pyvenv.cfg`), caches and `site-packages`, and
//! supports user-defined exclude globs.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use rayon::prelude::*;

use crate::model::ImportStmt;
use crate::parser::{extract_imports, ExtractOptions};

/// Directory names that are never descended into (unless given explicitly).
pub const DEFAULT_EXCLUDED_DIRS: &[&str] = &[
    "__pycache__",
    ".git",
    ".hg",
    ".svn",
    ".tox",
    ".nox",
    ".venv",
    "venv",
    "node_modules",
    "site-packages",
    "dist-packages",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".eggs",
    ".ipynb_checkpoints",
];

/// Options for [`discover`].
#[derive(Debug, Clone)]
pub struct ScanOptions {
    /// Files or directories to scan.
    pub paths: Vec<PathBuf>,
    /// Gitignore-style globs of paths to skip.
    pub exclude: Vec<String>,
    /// Honour `.gitignore`, `.ignore` and git exclude files.
    pub respect_gitignore: bool,
    /// Descend into hidden directories.
    pub include_hidden: bool,
    /// Follow symbolic links.
    pub follow_links: bool,
    /// Files larger than this many bytes are skipped.
    pub max_file_size: u64,
    /// Also include `.ipynb` notebooks.
    pub notebooks: bool,
}

/// A discovered source file together with the index of the scan root it belongs to.
#[derive(Debug, Clone)]
pub struct SourceFile {
    /// Canonical absolute path.
    pub path: PathBuf,
    /// Index into [`Discovery::roots`].
    pub root: usize,
}

/// Result of [`discover`].
#[derive(Debug)]
pub struct Discovery {
    /// Canonical scan roots (directories).
    pub roots: Vec<PathBuf>,
    /// Source files, sorted and de-duplicated.
    pub files: Vec<SourceFile>,
    /// Non-fatal problems met while walking.
    pub warnings: Vec<String>,
}

/// Parsed imports of one file.
#[derive(Debug)]
pub struct FileReport {
    /// The file that was parsed.
    pub file: SourceFile,
    /// Extracted imports (empty on error).
    pub imports: Vec<ImportStmt>,
    /// Read/parse error, if any.
    pub error: Option<String>,
}

fn build_globset(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for raw in patterns {
        let p = raw.trim().trim_start_matches("./").trim_end_matches('/');
        if p.is_empty() {
            continue;
        }
        let prefixed = if p.starts_with("**/") {
            p.to_string()
        } else {
            format!("**/{p}")
        };
        let mut variants = vec![p.to_string(), prefixed.clone()];
        if !p.ends_with("/**") {
            variants.push(format!("{p}/**"));
            variants.push(format!("{prefixed}/**"));
        }
        for variant in variants {
            let glob =
                Glob::new(&variant).with_context(|| format!("invalid exclude pattern '{raw}'"))?;
            builder.add(glob);
        }
    }
    builder.build().context("cannot compile exclude patterns")
}

fn root_index(roots: &[PathBuf], path: &Path) -> usize {
    roots
        .iter()
        .enumerate()
        .filter(|(_, root)| path.starts_with(root))
        .max_by_key(|(_, root)| root.components().count())
        .map(|(idx, _)| idx)
        .unwrap_or(0)
}

fn keep_entry(entry: &ignore::DirEntry, roots: &[PathBuf], globs: &GlobSet) -> bool {
    if entry.depth() == 0 {
        return true;
    }
    let path = entry.path();
    let is_dir = entry.file_type().is_some_and(|t| t.is_dir());
    if is_dir {
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if DEFAULT_EXCLUDED_DIRS.contains(&name) || name.ends_with(".egg-info") {
                return false;
            }
        }
        if path.join("pyvenv.cfg").is_file() {
            return false;
        }
    }
    if !globs.is_empty() {
        let root = &roots[root_index(roots, path)];
        let relative = path.strip_prefix(root).unwrap_or(path);
        if globs.is_match(relative) {
            return false;
        }
    }
    true
}

fn is_source(path: &Path, notebooks: bool) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => {
            let ext = ext.to_ascii_lowercase();
            ext == "py" || ext == "pyw" || (notebooks && ext == "ipynb")
        }
        None => false,
    }
}

/// Finds all Python sources below the given paths.
pub fn discover(opts: &ScanOptions) -> Result<Discovery> {
    let globs = Arc::new(build_globset(&opts.exclude)?);

    let mut roots: Vec<PathBuf> = Vec::new();
    let mut walk_dirs: Vec<PathBuf> = Vec::new();
    let mut explicit_files: Vec<PathBuf> = Vec::new();
    for p in &opts.paths {
        let canonical =
            fs::canonicalize(p).with_context(|| format!("cannot access '{}'", p.display()))?;
        if canonical.is_dir() {
            roots.push(canonical.clone());
            walk_dirs.push(canonical);
        } else {
            let parent = canonical
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| canonical.clone());
            roots.push(parent);
            explicit_files.push(canonical);
        }
    }
    roots.sort();
    roots.dedup();
    walk_dirs.sort();
    walk_dirs.dedup();

    let mut paths: Vec<PathBuf> = explicit_files;
    let mut warnings = Vec::new();

    if !walk_dirs.is_empty() {
        let mut builder = WalkBuilder::new(&walk_dirs[0]);
        for dir in &walk_dirs[1..] {
            builder.add(dir);
        }
        let respect = opts.respect_gitignore;
        builder
            .hidden(!opts.include_hidden)
            .follow_links(opts.follow_links)
            .git_ignore(respect)
            .git_global(respect)
            .git_exclude(respect)
            .ignore(respect)
            .parents(respect)
            .require_git(false)
            .max_filesize(Some(opts.max_file_size));

        let filter_roots = roots.clone();
        let filter_globs = Arc::clone(&globs);
        builder.filter_entry(move |entry| keep_entry(entry, &filter_roots, &filter_globs));

        for result in builder.build() {
            match result {
                Ok(entry) => {
                    let is_file = entry.file_type().is_some_and(|t| t.is_file());
                    if is_file && is_source(entry.path(), opts.notebooks) {
                        paths.push(entry.into_path());
                    }
                }
                Err(err) => warnings.push(err.to_string()),
            }
        }
    }

    paths.sort();
    paths.dedup();
    let files = paths
        .into_iter()
        .map(|path| {
            let root = root_index(&roots, &path);
            SourceFile { path, root }
        })
        .collect();

    Ok(Discovery {
        roots,
        files,
        warnings,
    })
}

fn is_notebook(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ipynb"))
}

fn notebook_source(json: &str) -> Result<String> {
    let value: serde_json::Value = serde_json::from_str(json).context("invalid notebook JSON")?;
    let cells = value
        .get("cells")
        .and_then(|c| c.as_array())
        .context("notebook has no 'cells' array")?;
    let mut out = String::new();
    for cell in cells {
        if cell.get("cell_type").and_then(|t| t.as_str()) != Some("code") {
            continue;
        }
        match cell.get("source") {
            Some(serde_json::Value::String(s)) => out.push_str(s),
            Some(serde_json::Value::Array(lines)) => {
                for line in lines {
                    if let Some(s) = line.as_str() {
                        out.push_str(s);
                    }
                }
            }
            _ => {}
        }
        out.push('\n');
    }
    Ok(out)
}

fn read_source(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("cannot read '{}'", path.display()))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if is_notebook(path) {
        notebook_source(&text)
    } else {
        Ok(text)
    }
}

/// Parses all files in parallel, preserving input order.
pub fn parse_files(files: &[SourceFile], opts: ExtractOptions) -> Vec<FileReport> {
    files
        .par_iter()
        .map(|file| match read_source(&file.path) {
            Ok(source) => FileReport {
                file: file.clone(),
                imports: extract_imports(&source, opts),
                error: None,
            },
            Err(err) => FileReport {
                file: file.clone(),
                imports: Vec::new(),
                error: Some(format!("{err:#}")),
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, rel: &str, content: &str) {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn options(dir: &Path) -> ScanOptions {
        ScanOptions {
            paths: vec![dir.to_path_buf()],
            exclude: Vec::new(),
            respect_gitignore: true,
            include_hidden: false,
            follow_links: false,
            max_file_size: 1_000_000,
            notebooks: false,
        }
    }

    fn names(d: &Discovery) -> Vec<String> {
        d.files
            .iter()
            .map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn skips_virtualenvs_and_caches() {
        let tmp = tempfile::Builder::new()
            .prefix("reqsleuth-")
            .tempdir()
            .unwrap();
        write(tmp.path(), "app.py", "import os\n");
        write(tmp.path(), "env/pyvenv.cfg", "home = /usr\n");
        write(tmp.path(), "env/lib/x.py", "import nope\n");
        write(tmp.path(), "__pycache__/y.py", "import nope\n");
        write(tmp.path(), "pkg/site-packages/z.py", "import nope\n");
        let found = discover(&options(tmp.path())).unwrap();
        assert_eq!(names(&found), ["app.py"]);
    }

    #[test]
    fn exclude_globs_work() {
        let tmp = tempfile::Builder::new()
            .prefix("reqsleuth-")
            .tempdir()
            .unwrap();
        write(tmp.path(), "src/a.py", "");
        write(tmp.path(), "tests/b.py", "");
        write(tmp.path(), "src/migrations/c.py", "");
        let mut opts = options(tmp.path());
        opts.exclude = vec!["tests".into(), "**/migrations/**".into()];
        let found = discover(&opts).unwrap();
        assert_eq!(names(&found), ["a.py"]);
    }

    #[test]
    fn notebooks_are_opt_in() {
        let tmp = tempfile::Builder::new()
            .prefix("reqsleuth-")
            .tempdir()
            .unwrap();
        write(
            tmp.path(),
            "n.ipynb",
            r#"{"cells":[{"cell_type":"code","source":["import seaborn\n","import os"]},{"cell_type":"markdown","source":["import fake"]}]}"#,
        );
        assert!(discover(&options(tmp.path())).unwrap().files.is_empty());

        let mut opts = options(tmp.path());
        opts.notebooks = true;
        let found = discover(&opts).unwrap();
        let reports = parse_files(&found.files, ExtractOptions::default());
        let modules: Vec<&str> = reports[0]
            .imports
            .iter()
            .map(|i| i.module.as_str())
            .collect();
        assert_eq!(modules, ["seaborn", "os"]);
    }
}
