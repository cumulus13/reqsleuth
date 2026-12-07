# Security policy

## Supported versions

Only the latest released version receives fixes.

## Reporting a vulnerability

Please **do not** open a public issue. Use GitHub's *Report a vulnerability* (Security tab) or email the maintainers. You will get an answer within 7 days.

## Scope notes

- reqsleuth only reads source files; it never executes scanned code.
- `--pin` starts the interpreter given by `--python` (default `python3`) with a fixed script. Only point it at interpreters you trust.
- Output is written with an atomic rename inside the target directory.
