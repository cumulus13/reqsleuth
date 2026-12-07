# Configuration

reqsleuth looks for a configuration file in the first scanned directory, in this order:

1. `.reqsleuth.toml`
2. `reqsleuth.toml`
3. `[tool.reqsleuth]` in `pyproject.toml`

Use `--config FILE` to pick one explicitly or `--no-config` to ignore all of them.

List values are **merged** with command-line values. Scalars given on the command line win.

## Reference

| Key | Type | Description |
|-----|------|-------------|
| `exclude` | list of strings | Gitignore-style globs to skip |
| `ignore` | list of strings | Import/distribution names to drop |
| `src` | list of paths | Extra source roots for local detection |
| `stdlib` | list of strings | Extra names to treat as built-in |
| `skip-type-checking` | bool | Drop typing-only imports |
| `dynamic` | bool | Detect `import_module("x")` (default `true`) |
| `notebooks` | bool | Scan `.ipynb` |
| `output` | path | Default output file |
| `[map]` | table | `import_name = "distribution"` |

Unknown keys are rejected so typos do not go unnoticed.

## Example `.reqsleuth.toml`

```toml
exclude = ["tests", "docs", "**/migrations/**"]
ignore  = ["setuptools", "pip"]
src     = ["lib"]
skip-type-checking = true
output  = "requirements/base.txt"

[map]
yaml = "ruamel.yaml"
"google.cloud.ndb" = "google-cloud-ndb"
```

## Example `pyproject.toml`

```toml
[tool.reqsleuth]
exclude = ["tests"]
dynamic = false

[tool.reqsleuth.map]
foo = "foo-python"
```

## 👤 Author

[Hadi Cahyadi](mailto:cumulus13@gmail.com)


[![Buy Me a Coffee](https://www.buymeacoffee.com/assets/img/custom_images/orange_img.png)](https://www.buymeacoffee.com/cumulus13)

[![Donate via Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/cumulus13)

[Support me on Patreon](https://www.patreon.com/cumulus13)
