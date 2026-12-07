# Publishing

## 1. Pick and verify the crate name

The name `reqsleuth` was chosen because no crate with that name turned up in searches. Names can be taken at any time, so verify right before publishing:

```bash
cargo search reqsleuth          # should list no exact match
cargo publish --dry-run         # also fails early if the name is taken
```

Fallback names: `pyreqsleuth`, `importsleuth`, `reqsnoop`. If you rename, update `Cargo.toml` (`name`, `[[bin]]`), `CARGO_BIN_EXE_*` in `tests/cli.rs`, the `--completions` name in `src/app.rs`, and the docs.

## 2. One-time setup

1. Create the GitHub repository and replace `YOUR_GITHUB_USER` everywhere (`Cargo.toml`, README, docs).
2. Run `cargo fmt && cargo clippy --fix --allow-dirty && cargo test` once, then commit **`Cargo.lock`** (this is a binary crate).
3. Create a crates.io API token (Account Settings → API Tokens, scope `publish-new` + `publish-update`) and store it as the repository secret `CARGO_REGISTRY_TOKEN`.
4. (Recommended) Create a GitHub environment named `release` with required reviewers and move the secret there.

## 3. Release process

```mermaid
flowchart TD
    A[Update version in Cargo.toml<br/>and CHANGELOG.md] --> B[Merge to main, CI green]
    B --> C[git tag vX.Y.Z && git push --tags]
    C --> D[release.yml: verify tag == Cargo.toml version]
    D --> E[Run tests]
    E --> F[Build binaries<br/>linux gnu/musl/arm64, macOS x64/arm64, windows]
    F --> G[Create GitHub release<br/>archives + SHA256SUMS]
    E --> H[cargo publish to crates.io]
```

```bash
# example
sed -i 's/^version = ".*"/version = "0.1.0"/' Cargo.toml
cargo build && git commit -am "release: v0.1.0"
git tag v0.1.0 && git push origin main --tags
```

## 4. Manual publish (fallback)

```bash
cargo login
cargo package --list      # inspect the files that will be uploaded
cargo publish
```

## 5. After publishing

- `cargo install reqsleuth` should work.
- docs.rs builds automatically from the doc comments.
- To retract a broken release: `cargo yank --version X.Y.Z`.

## Versioning policy

Semantic Versioning. Changes of CLI flags, output format or the MSRV are documented in `CHANGELOG.md`.

## 👤 Author

[Hadi Cahyadi](mailto:cumulus13@gmail.com)


[![Buy Me a Coffee](https://www.buymeacoffee.com/assets/img/custom_images/orange_img.png)](https://www.buymeacoffee.com/cumulus13)

[![Donate via Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/cumulus13)

[Support me on Patreon](https://www.patreon.com/cumulus13)
