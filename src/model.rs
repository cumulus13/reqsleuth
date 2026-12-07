//! Plain data types shared by the parser and the analyzer.

use serde::Serialize;

/// Where an imported module comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// Part of the Python standard library (built-in module).
    Stdlib,
    /// Installed from an external distribution (PyPI).
    ThirdParty,
    /// Resolves to a module or package inside the scanned project.
    Local,
    /// Relative import (`from . import x`), always project-internal.
    Relative,
}

/// How an import was written in the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImportKind {
    /// `import a.b`
    Import,
    /// `from a.b import c`
    From,
    /// `__import__("a")` or `importlib.import_module("a")` with a literal.
    Dynamic,
}

/// Lexical context of an import statement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Context {
    /// Inside a `try:` / `except:` block (typically an optional dependency).
    pub guarded: bool,
    /// Inside an `if TYPE_CHECKING:` block (never executed at runtime).
    pub type_checking: bool,
}

/// One import occurrence found in a source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportStmt {
    /// Dotted module path, empty for `from . import x`.
    pub module: String,
    /// Number of leading dots of a relative import (0 = absolute).
    pub level: usize,
    /// 1-based line number of the statement.
    pub line: usize,
    /// Names listed by `from x import a, b as c` (empty for other forms and for `*`).
    pub names: Vec<String>,
    /// Syntactic form of the import.
    pub kind: ImportKind,
    /// Surrounding block context.
    pub context: Context,
}

impl ImportStmt {
    /// First segment of the dotted module path (`"os"` for `os.path`).
    pub fn top_level(&self) -> &str {
        self.module.split('.').next().unwrap_or("")
    }
}
