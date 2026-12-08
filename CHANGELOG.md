# Changelog

All notable changes are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/) and the project uses [Semantic Versioning](https://semver.org/).

## [0.1.7]
- Version detection from virtual environments: `--pin`, `--venv`, `--site-packages`, `--require-installed`. Versions are read from `*.dist-info` metadata (uv, pip, virtualenv, venv, poetry, pdm, pipenv, conda); `VIRTUAL_ENV`, `CONDA_PREFIX` and `.venv`-style folders are auto-detected. Import names are mapped to installed distributions via `top_level.txt`/`RECORD`.
- `installed_version` in the JSON report.

### [0.1.2]
- Minimum supported Rust version is now 1.85 (current releases of `toml`, `indexmap` and `hashbrown` require it).

## [0.1.0]

### Added
- Recursive scanning of `.py`, `.pyw` and (opt-in) `.ipynb` files.
- Lexer-based import extraction tolerant to syntax errors.
- Classification into standard library, local and third-party modules.
- Import → PyPI distribution mapping with namespace heuristics and user overrides.
- `try/except` and `if TYPE_CHECKING:` awareness, dynamic import detection.
- Output formats: `requirements`, `json`, `pyproject`.
- `--check`/`--strict`, `--preserve`, `--pin`, `--annotate`, `--report`.
- Configuration via `.reqsleuth.toml`, `reqsleuth.toml` or `[tool.reqsleuth]`.
- Shell completions, atomic writes, gitignore and virtualenv awareness.
- `from x import y` handling for namespace packages (`google.cloud`, `azure`): each imported name is resolved on its own.
- Python 2 legacy stdlib names (`urllib2`, `ConfigParser`, …) are treated as built-in unless a local module shadows them.
- `cargo binstall` metadata and a `.pre-commit-hooks.yaml` hook.
- A closed stdout pipe (`reqsleuth -o - | head`) exits quietly with status 0.
