# Publishing

Everything runs in GitHub Actions. Nothing has to be installed or executed locally.

## One-time setup (in the GitHub web UI)

1. Replace `YOUR_GITHUB_USER` in `Cargo.toml` and the docs (edit the files on GitHub or push them).
2. Create a crates.io API token (Account Settings → API Tokens, scopes `publish-new` and `publish-update`).
3. Add it as repository secret **`CARGO_REGISTRY_TOKEN`** (Settings → Secrets and variables → Actions).
4. Settings → Actions → General → *Workflow permissions* → **Read and write permissions** (the autofix and release workflows push commits and tags).

## Workflows

| Workflow | Trigger | What it does |
|----------|---------|--------------|
| `autofix.yml` | every push to a branch | `cargo fmt`, `cargo clippy --fix`, creates `Cargo.lock`, commits the result and re-runs CI |
| `ci.yml` | push to `main`, PRs, manual | clippy (`-D warnings`), tests on Linux/macOS/Windows, MSRV 1.85, rustdoc, `cargo package` |
| `security.yml` | weekly, `Cargo.*` changes, manual | `cargo audit` |
| `prepare-release.yml` | **manual** | validates the version, checks the crate name on crates.io, bumps `Cargo.toml` and `CHANGELOG.md`, runs the tests, commits, tags and starts `release.yml` |
| `release.yml` | tag `vX.Y.Z` or started by `prepare-release` | tests, builds binaries for 6 targets, creates the GitHub release with `SHA256SUMS`, publishes to crates.io |

## Releasing

Actions tab → **Prepare release** → *Run workflow* → enter the version (e.g. `0.1.0`).

```mermaid
flowchart TD
    A[Run workflow: Prepare release] --> B[Validate version + check crate name]
    B --> C[Bump Cargo.toml + CHANGELOG, run tests]
    C --> D[Commit + tag vX.Y.Z]
    D --> E[release.yml]
    E --> F[Verify tag == Cargo.toml version]
    F --> G[Tests]
    G --> H[Build 6 targets]
    H --> I[GitHub release + SHA256SUMS]
    G --> J[Publish to crates.io]
```

## Crate name

`reqsleuth` was chosen because no crate with that name turned up in searches. The *Prepare release* workflow reports the crates.io status of the name in its log (`not taken yet` or a warning). If it is taken, change `name` in `Cargo.toml` (and the binary name in `[[bin]]`, `tests/cli.rs`, `src/app.rs`). Fallback names: `pyreqsleuth`, `importsleuth`, `reqsnoop`.

## After publishing

- docs.rs builds automatically from the doc comments.
- To retract a broken release run the *Yank* step manually from crates.io (`Versions` tab) or publish a fixed patch version with *Prepare release*.

## Versioning policy

Semantic Versioning. Changes of CLI flags, output format or the MSRV are documented in `CHANGELOG.md`.

## 👤 Author

[Hadi Cahyadi](mailto:cumulus13@gmail.com)


[![Buy Me a Coffee](https://www.buymeacoffee.com/assets/img/custom_images/orange_img.png)](https://www.buymeacoffee.com/cumulus13)

[![Donate via Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/cumulus13)

[Support me on Patreon](https://www.patreon.com/cumulus13)
