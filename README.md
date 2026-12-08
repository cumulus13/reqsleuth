# reqsleuth

[![CI](https://github.com/YOUR_GITHUB_USER/reqsleuth/actions/workflows/ci.yml/badge.svg)](https://github.com/YOUR_GITHUB_USER/reqsleuth/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/reqsleuth.svg)](https://crates.io/crates/reqsleuth)
[![docs.rs](https://img.shields.io/docsrs/reqsleuth)](https://docs.rs/reqsleuth)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**Detect which Python imports are third-party, which are built-in, and which are yours — then write the third-party ones to `requirements.txt`.**

`reqsleuth` walks a Python project recursively, extracts every import with a fast error-tolerant lexer (no Python interpreter required), classifies each one as **standard library**, **local** or **third-party**, maps import names to their PyPI distribution (`import yaml` → `PyYAML`) and writes the result to `requirements.txt` (or any file passed with `-o`).

> Bahasa Indonesia: lihat [README.id.md](README.id.md).

## Features

- **Accurate classification** – stdlib (CPython 3.8–3.14 union), local modules (files, packages, `src/` layout, extra roots) and third-party packages.
- **Import → distribution mapping** – curated table (`PIL` → `Pillow`, `cv2` → `opencv-python`, `sklearn` → `scikit-learn`, …) plus heuristics for `google.cloud.*` and `azure.*`; extend with `--map`.
- **Robust parsing** – strings, comments, triple quotes, line continuations, multi-line `from x import (...)`, `;` statements, `if x: import y`, CRLF, BOM, Python 2 files and broken syntax never crash the scan.
- **Context aware** – flags imports inside `try/except` (optional) or `if TYPE_CHECKING:`; `--skip-type-checking` drops the latter.
- **All import forms** – `import a.b as c`, `from a import b`, `from a import (b, c)`; namespace packages resolve per imported name (`from google.cloud import storage` → `google-cloud-storage`); Python 2 fallbacks such as `urllib2` are recognised as built-in.
- **Dynamic imports** – `__import__("x")` and `importlib.import_module("x")` with a literal argument.
- **Jupyter notebooks** – `--notebooks` scans code cells of `.ipynb`.
- **Fast** – parallel parsing (rayon), `.gitignore` aware, skips virtualenvs (`pyvenv.cfg`), `site-packages`, caches.
- **CI friendly** – `--check` exits `1` when `requirements.txt` misses imported packages (`--strict` also flags unused entries).
- **Safe writes** – atomic file replacement; `--preserve` keeps your existing version pins.
- **Version pinning** – `--pin exact|min|compatible` reads installed versions through `importlib.metadata`.
- **Multiple formats** – `requirements`, `json` (full report) and `pyproject` (`dependencies = [...]`).
- **Config files** – `.reqsleuth.toml`, `reqsleuth.toml` or `[tool.reqsleuth]` in `pyproject.toml`.
- **Shell completions** – `reqsleuth --completions bash|zsh|fish|powershell|elvish`.

## Installation

```bash
cargo install reqsleuth
```

Prebuilt binaries for Linux, macOS and Windows are attached to every [GitHub release](https://github.com/YOUR_GITHUB_USER/reqsleuth/releases) and work with `cargo binstall reqsleuth`.

Use it as a [pre-commit](https://pre-commit.com) hook:

```yaml
repos:
  - repo: https://github.com/YOUR_GITHUB_USER/reqsleuth
    rev: v0.1.0
    hooks:
      - id: reqsleuth-check
```
(requires `reqsleuth` on the `PATH`).

## Quick start

```bash
reqsleuth                       # scan ., write ./requirements.txt
reqsleuth src tests -o reqs.txt # several paths, custom output
reqsleuth -o -                  # print to stdout
reqsleuth --report              # also print built-in / local / external breakdown
reqsleuth --check               # CI: fail if requirements.txt is out of date
reqsleuth --pin compatible      # requests~=2.31 using the active Python
```

Example `--report` output:

```text
Files scanned: 42

External packages (4):
  numpy                        import numpy  (7 usages)
  PyYAML                       import yaml  (2 usages)
  requests                     import requests  (5 usages)
  ujson                        import ujson  (1 usage)  [optional]

Built-in / standard library (11):
  argparse, collections, json, logging, os, pathlib, re, sys, typing, ...

Local modules (3):
  helpers, pkg, settings
```

## How it works

```mermaid
flowchart LR
    A[Paths] --> B[Discover files<br/>gitignore, venv, globs]
    B --> C[Parallel lexer<br/>extract imports]
    C --> D{Classify}
    D -->|stdlib list| E[Built-in]
    D -->|project index| F[Local]
    D -->|otherwise| G[Third-party]
    G --> H[Map import → PyPI name]
    H --> I[Pin / preserve versions]
    I --> J[(requirements.txt)]
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for more diagrams.

## Documentation

| Document | Content |
|----------|---------|
| [docs/USAGE.md](docs/USAGE.md) | Every option with examples, CI recipes, exit codes |
| [docs/CONFIGURATION.md](docs/CONFIGURATION.md) | Configuration file reference |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Design, modules, Mermaid diagrams |
| [docs/PUBLISHING.md](docs/PUBLISHING.md) | Releasing to crates.io and GitHub |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Development workflow |
| [SECURITY.md](SECURITY.md) | Reporting vulnerabilities |
| [CHANGELOG.md](CHANGELOG.md) | Release notes |

## Limitations

- Import analysis is static. Computed names (`import_module(name)`) and plugins loaded at runtime cannot be detected.
- Versions are only added with `--pin` (installed packages) or `--preserve` (existing file). reqsleuth never contacts PyPI.
- A local directory that shadows a PyPI package name is treated as local.
- The mapping table is curated, not exhaustive. Use `--map IMPORT=DIST` for the rest.

## Minimum supported Rust version

Rust **1.85**. Raising it is considered a minor-version change.

## License

MIT – see [LICENSE](LICENSE).

## 👤 Author

[Hadi Cahyadi](mailto:cumulus13@gmail.com)


[![Buy Me a Coffee](https://www.buymeacoffee.com/assets/img/custom_images/orange_img.png)](https://www.buymeacoffee.com/cumulus13)

[![Donate via Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/cumulus13)

[Support me on Patreon](https://www.patreon.com/cumulus13)
