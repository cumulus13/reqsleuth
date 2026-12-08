//! # reqsleuth
//!
//! A fast, dependency-light toolkit (and CLI) that scans Python sources,
//! classifies every import as **standard library**, **local** or
//! **third-party**, and produces a `requirements.txt`.
//!
//! The crate is split into small modules so every stage can be used on its own:
//!
//! | Module           | Responsibility                                              |
//! |------------------|-------------------------------------------------------------|
//! | [`parser`]       | Lexer-based import extraction (no Python needed)            |
//! | [`scan`]         | Gitignore-aware file discovery and parallel parsing         |
//! | [`analyze`]      | Classification (stdlib / local / third-party) + aggregation |
//! | [`mapping`]      | Import name → PyPI distribution name (`yaml` → `PyYAML`)    |
//! | [`venv`]         | Environment detection, installed versions and import names  |
//! | [`versions`]     | Formatting of version specifiers (`==`, `>=`, `~=`)         |
//! | [`output`]       | Rendering (requirements / JSON / pyproject) and atomic I/O  |
//! | [`requirements`] | Parsing of existing requirements files                      |
//! | [`config`]       | `.reqsleuth.toml` / `[tool.reqsleuth]` support              |
//!
//! ## Example
//!
//! ```
//! use reqsleuth::parser::{extract_imports, ExtractOptions};
//!
//! let imports = extract_imports("import os\nimport requests\n", ExtractOptions::default());
//! assert_eq!(imports.len(), 2);
//! assert_eq!(imports[1].module, "requests");
//! ```

pub mod analyze;
pub mod app;
pub mod cli;
pub mod config;
pub mod mapping;
pub mod model;
pub mod output;
pub mod parser;
pub mod requirements;
pub mod scan;
pub mod stdlib;
pub mod venv;
pub mod versions;

pub use app::run;
