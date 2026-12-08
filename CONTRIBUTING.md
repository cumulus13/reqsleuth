# Contributing

Thanks for helping! Bug reports, mapping additions and parser edge cases are especially welcome.

## Setup

Fork the repository and push a branch; all checks run in GitHub Actions.

## Before opening a PR

Formatting (`cargo fmt`), machine-fixable clippy warnings and `Cargo.lock` are handled by the
**Autofix** workflow, which commits the fixes to your branch. CI then runs clippy with
`-D warnings`, the tests on Linux/macOS/Windows, the MSRV build and rustdoc.
Just push and watch the Actions tab.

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
