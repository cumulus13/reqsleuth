//! Classification and aggregation of imports.
//!
//! Every import is classified as [`Origin::Stdlib`], [`Origin::Local`],
//! [`Origin::Relative`] or [`Origin::ThirdParty`]; third-party imports are then
//! grouped by the PyPI distribution that provides them.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::mapping::DistMap;
use crate::model::{ImportKind, ImportStmt, Origin};
use crate::requirements::normalize_name;
use crate::scan::{FileReport, SourceFile};
use crate::stdlib::{is_legacy_py2, is_stdlib};

/// Settings for [`analyze`].
#[derive(Debug, Clone)]
pub struct AnalyzeOptions {
    /// Normalised import/distribution names to drop from the result.
    pub ignore: HashSet<String>,
    /// Drop imports that only occur under `if TYPE_CHECKING:`.
    pub skip_type_checking: bool,
    /// Additional module names to treat as standard library.
    pub extra_stdlib: HashSet<String>,
    /// Additional source roots for local-module detection.
    pub src_roots: Vec<PathBuf>,
    /// Import → distribution mapping.
    pub map: DistMap,
    /// Directory used to shorten displayed paths.
    pub cwd: PathBuf,
}

/// A single place where a package is imported.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Usage {
    /// Path of the file (relative to the working directory when possible).
    pub file: String,
    /// 1-based line number.
    pub line: usize,
}

/// A third-party distribution required by the project.
#[derive(Debug, Clone, Serialize)]
pub struct Dependency {
    /// Distribution name used in the requirements output.
    pub name: String,
    /// Import names that resolved to this distribution.
    pub modules: BTreeSet<String>,
    /// All import sites.
    pub usages: Vec<Usage>,
    /// Every usage sits in a `try:` / `except:` block.
    pub optional: bool,
    /// Every usage sits in an `if TYPE_CHECKING:` block.
    pub type_checking_only: bool,
    /// Every usage is a dynamic `import_module("…")` call.
    pub dynamic_only: bool,
    /// Version found in the selected Python environment (`--pin`, `--venv`, …).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installed_version: Option<String>,
}

/// How often a stdlib or local module is imported.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ModuleUse {
    /// Number of import statements.
    pub count: usize,
}

/// Aggregated result of a scan.
#[derive(Debug, Default, Serialize)]
pub struct Analysis {
    /// Number of files that were parsed.
    pub files_scanned: usize,
    /// Number of files that could not be read.
    pub files_with_errors: usize,
    /// Third-party distributions keyed by normalised name.
    pub external: BTreeMap<String, Dependency>,
    /// Standard-library modules keyed by top-level name.
    pub stdlib: BTreeMap<String, ModuleUse>,
    /// Project-local modules keyed by top-level name.
    pub local: BTreeMap<String, ModuleUse>,
    /// Non-fatal problems.
    pub warnings: Vec<String>,
}

/// Index of the Python modules that exist inside the scanned project.
#[derive(Debug)]
pub struct LocalIndex {
    dirs: HashMap<PathBuf, HashSet<String>>,
    roots: Vec<PathBuf>,
    extra: Vec<PathBuf>,
    self_names: Vec<Option<String>>,
}

impl LocalIndex {
    /// Builds the index from the discovered files.
    pub fn build(roots: &[PathBuf], files: &[SourceFile], extra_src: &[PathBuf]) -> Self {
        let mut dirs: HashMap<PathBuf, HashSet<String>> = HashMap::new();
        for file in files {
            let root = &roots[file.root];
            let Some(parent) = file.path.parent() else {
                continue;
            };
            if let Some(stem) = file.path.file_stem().and_then(|s| s.to_str()) {
                dirs.entry(parent.to_path_buf())
                    .or_default()
                    .insert(stem.to_string());
            }
            let mut current = parent;
            while current != root.as_path() && current.starts_with(root) {
                let Some(up) = current.parent() else {
                    break;
                };
                if let Some(name) = current.file_name().and_then(|n| n.to_str()) {
                    dirs.entry(up.to_path_buf())
                        .or_default()
                        .insert(name.to_string());
                }
                current = up;
            }
        }

        // A scan root that is itself a package (has __init__.py) may be imported by its own name.
        let self_names = roots
            .iter()
            .map(|root| {
                let is_package = dirs
                    .get(root)
                    .is_some_and(|names| names.contains("__init__"));
                if is_package {
                    root.file_name().and_then(|n| n.to_str()).map(String::from)
                } else {
                    None
                }
            })
            .collect();

        // `<root>/src` is a very common layout; treat it as a source root automatically.
        let mut extra: Vec<PathBuf> = extra_src.to_vec();
        for root in roots {
            let src = root.join("src");
            if src.is_dir() {
                extra.push(src);
            }
        }
        extra.sort();
        extra.dedup();

        Self {
            dirs,
            roots: roots.to_vec(),
            extra,
            self_names,
        }
    }

    /// Does `top` name a module/package of the project, as seen from `file`?
    pub fn is_local(&self, file: &SourceFile, top: &str) -> bool {
        if self
            .self_names
            .get(file.root)
            .and_then(|name| name.as_deref())
            == Some(top)
        {
            return true;
        }
        let root = &self.roots[file.root];
        let mut current = file.path.parent();
        while let Some(dir) = current {
            if self.dirs.get(dir).is_some_and(|names| names.contains(top)) {
                return true;
            }
            if dir == root.as_path() || !dir.starts_with(root) {
                break;
            }
            current = dir.parent();
        }
        self.extra
            .iter()
            .any(|d| d.join(top).is_dir() || d.join(format!("{top}.py")).is_file())
    }
}

fn classify(
    index: &LocalIndex,
    file: &SourceFile,
    imp: &ImportStmt,
    opts: &AnalyzeOptions,
) -> Origin {
    let top = imp.top_level();
    if imp.level > 0 || top.is_empty() {
        return Origin::Relative;
    }
    if is_stdlib(top) || opts.extra_stdlib.contains(top) {
        return Origin::Stdlib;
    }
    if index.is_local(file, top) {
        return Origin::Local;
    }
    if is_legacy_py2(top) {
        return Origin::Stdlib;
    }
    Origin::ThirdParty
}

struct Acc {
    name: String,
    modules: BTreeSet<String>,
    usages: Vec<Usage>,
    total: usize,
    guarded: usize,
    type_checking: usize,
    dynamic: usize,
}

impl Acc {
    fn finish(mut self) -> Dependency {
        self.usages.sort();
        self.usages.dedup();
        let optional = self.guarded == self.total;
        let type_checking_only = self.type_checking == self.total;
        let dynamic_only = self.dynamic == self.total;
        Dependency {
            name: self.name,
            modules: self.modules,
            usages: self.usages,
            optional,
            type_checking_only,
            dynamic_only,
            installed_version: None,
        }
    }
}

fn display_module(module: &str) -> String {
    let parts: Vec<&str> = module.split('.').collect();
    let keep = if matches!(parts[0], "google" | "azure") {
        3
    } else {
        1
    };
    parts
        .iter()
        .take(keep)
        .copied()
        .collect::<Vec<_>>()
        .join(".")
}

/// Shortens `path` relative to `cwd` when possible.
pub fn display_path(path: &Path, cwd: &Path) -> String {
    path.strip_prefix(cwd)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

fn bump(map: &mut BTreeMap<String, ModuleUse>, name: &str) {
    map.entry(name.to_string()).or_default().count += 1;
}

fn record_external(
    acc: &mut BTreeMap<String, Acc>,
    imp: &ImportStmt,
    shown_path: &str,
    opts: &AnalyzeOptions,
) {
    for (module, dist) in opts.map.resolve_import(&imp.module, &imp.names) {
        let key = normalize_name(&dist);
        if opts.ignore.contains(&key) || opts.ignore.contains(&normalize_name(imp.top_level())) {
            continue;
        }
        let entry = acc.entry(key).or_insert_with(|| Acc {
            name: dist.clone(),
            modules: BTreeSet::new(),
            usages: Vec::new(),
            total: 0,
            guarded: 0,
            type_checking: 0,
            dynamic: 0,
        });
        entry.modules.insert(display_module(&module));
        entry.usages.push(Usage {
            file: shown_path.to_string(),
            line: imp.line,
        });
        entry.total += 1;
        if imp.context.guarded {
            entry.guarded += 1;
        }
        if imp.context.type_checking {
            entry.type_checking += 1;
        }
        if imp.kind == ImportKind::Dynamic {
            entry.dynamic += 1;
        }
    }
}

/// Classifies all imports and groups third-party ones by distribution.
pub fn analyze(roots: &[PathBuf], reports: &[FileReport], opts: &AnalyzeOptions) -> Analysis {
    let files: Vec<SourceFile> = reports.iter().map(|r| r.file.clone()).collect();
    let index = LocalIndex::build(roots, &files, &opts.src_roots);

    let mut analysis = Analysis {
        files_scanned: reports.len(),
        ..Analysis::default()
    };
    let mut acc: BTreeMap<String, Acc> = BTreeMap::new();

    for report in reports {
        let shown = display_path(&report.file.path, &opts.cwd);
        if let Some(err) = &report.error {
            analysis.files_with_errors += 1;
            analysis.warnings.push(format!("{shown}: {err}"));
        }
        for imp in &report.imports {
            if opts.skip_type_checking && imp.context.type_checking {
                continue;
            }
            match classify(&index, &report.file, imp, opts) {
                Origin::Relative => {}
                Origin::Stdlib => bump(&mut analysis.stdlib, imp.top_level()),
                Origin::Local => bump(&mut analysis.local, imp.top_level()),
                Origin::ThirdParty => record_external(&mut acc, imp, &shown, opts),
            }
        }
    }

    analysis.external = acc.into_iter().map(|(k, v)| (k, v.finish())).collect();
    analysis
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Context;

    fn stmt(module: &str, level: usize, guarded: bool) -> ImportStmt {
        ImportStmt {
            module: module.to_string(),
            level,
            line: 1,
            names: Vec::new(),
            kind: ImportKind::Import,
            context: Context {
                guarded,
                type_checking: false,
            },
        }
    }

    fn opts() -> AnalyzeOptions {
        AnalyzeOptions {
            ignore: HashSet::new(),
            skip_type_checking: false,
            extra_stdlib: HashSet::new(),
            src_roots: Vec::new(),
            map: DistMap::builtin(),
            cwd: PathBuf::from("/"),
        }
    }

    #[test]
    fn classifies_without_local_modules() {
        let root = PathBuf::from("/proj");
        let file = SourceFile {
            path: PathBuf::from("/proj/a.py"),
            root: 0,
        };
        let index = LocalIndex::build(
            std::slice::from_ref(&root),
            std::slice::from_ref(&file),
            &[],
        );
        let o = opts();
        assert_eq!(
            classify(&index, &file, &stmt("os.path", 0, false), &o),
            Origin::Stdlib
        );
        assert_eq!(
            classify(&index, &file, &stmt("yaml", 0, false), &o),
            Origin::ThirdParty
        );
        assert_eq!(
            classify(&index, &file, &stmt("a", 0, false), &o),
            Origin::Local
        );
        assert_eq!(
            classify(&index, &file, &stmt("", 1, false), &o),
            Origin::Relative
        );
    }

    #[test]
    fn legacy_python2_modules_are_builtin_unless_local() {
        let root = PathBuf::from("/proj");
        let files = [
            SourceFile {
                path: PathBuf::from("/proj/a.py"),
                root: 0,
            },
            SourceFile {
                path: PathBuf::from("/proj/Queue.py"),
                root: 0,
            },
        ];
        let index = LocalIndex::build(std::slice::from_ref(&root), &files, &[]);
        let o = opts();
        assert_eq!(
            classify(&index, &files[0], &stmt("urllib2", 0, true), &o),
            Origin::Stdlib
        );
        assert_eq!(
            classify(&index, &files[0], &stmt("Queue", 0, false), &o),
            Origin::Local
        );
    }

    #[test]
    fn namespace_from_imports_produce_one_dependency_per_name() {
        let mut acc = BTreeMap::new();
        let o = opts();
        let mut imp = stmt("google.cloud", 0, false);
        imp.names = vec!["storage".to_string(), "bigquery".to_string()];
        record_external(&mut acc, &imp, "a.py", &o);
        let keys: Vec<&str> = acc.keys().map(String::as_str).collect();
        assert_eq!(keys, ["google-cloud-bigquery", "google-cloud-storage"]);
    }

    #[test]
    fn optional_flag_requires_all_usages_guarded() {
        let mut acc = BTreeMap::new();
        let o = opts();
        record_external(&mut acc, &stmt("ujson", 0, true), "a.py", &o);
        record_external(&mut acc, &stmt("ujson", 0, false), "b.py", &o);
        let dep = acc.remove("ujson").unwrap().finish();
        assert!(!dep.optional);
        assert_eq!(dep.usages.len(), 2);
    }

    #[test]
    fn ignore_list_matches_import_and_distribution_names() {
        let mut acc = BTreeMap::new();
        let mut o = opts();
        o.ignore.insert("pyyaml".to_string());
        record_external(&mut acc, &stmt("yaml", 0, false), "a.py", &o);
        assert!(acc.is_empty());
    }
}
