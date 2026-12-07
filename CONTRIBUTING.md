# Contributing

Thanks for helping! Bug reports, mapping additions and parser edge cases are especially welcome.

## Setup

```bash
git clone https://github.com/YOUR_GITHUB_USER/reqsleuth && cd reqsleuth
cargo test
```

## Before opening a PR

```bash
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
```

## Guidelines

- Add a test for every bug fix (a parser test in `src/parser.rs` for lexing issues, `tests/cli.rs` for behaviour).
- New import → distribution mappings go into `BUILTIN` in `src/mapping.rs`; keep the list grouped sensibly and only add names that differ from the import name.
- New standard-library modules go into `STDLIB_MODULES` in `src/stdlib.rs`.
- No `unsafe` code (`unsafe_code = "forbid"`).
- Keep the output deterministic (no timestamps, sorted collections).
- Update `CHANGELOG.md` under *Unreleased*.
- Commit messages: imperative mood (`Fix …`, `Add …`).

## Code of conduct

Participation is governed by [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
