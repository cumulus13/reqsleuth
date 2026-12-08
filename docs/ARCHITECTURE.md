# Architecture

reqsleuth is a library plus a thin binary. Every stage is a separate module with a small, testable API.

## Pipeline

```mermaid
flowchart LR
    CLI[cli.rs<br/>clap] --> APP[app.rs<br/>orchestration]
    CFG[config.rs<br/>.reqsleuth.toml] --> APP
    APP --> SCAN[scan.rs<br/>discover + parse]
    SCAN --> PARSER[parser.rs<br/>lexer]
    SCAN --> ANALYZE[analyze.rs<br/>classify + aggregate]
    ANALYZE --> STD[stdlib.rs]
    ANALYZE --> MAP[mapping.rs]
    APP --> VENV[venv.rs<br/>site-packages metadata]
    VENV --> ANALYZE
    APP --> VER[versions.rs<br/>--pin formatting]
    APP --> OUT[output.rs<br/>render + atomic write]
    OUT --> REQ[(requirements.txt)]
```

## Sequence of one run

```mermaid
sequenceDiagram
    participant U as User
    participant A as app::run
    participant S as scan
    participant P as parser
    participant N as analyze
    participant V as versions
    participant O as output
    U->>A: reqsleuth src -o requirements.txt
    A->>A: load config, merge CLI options
    A->>S: discover(paths, excludes)
    S-->>A: files + roots
    A->>S: parse_files (rayon, parallel)
    S->>P: extract_imports(source)
    P-->>S: ImportStmt list
    S-->>A: FileReport list
    A->>N: analyze(reports)
    N-->>A: Analysis (external / stdlib / local)
    opt --pin
        A->>V: installed_versions(python, names)
        V-->>A: name -> version
    end
    alt --check
        A->>O: check(existing, analysis)
        O-->>U: exit 0 or 1
    else write
        A->>O: render + write_atomic
        O-->>U: requirements.txt
    end
```

## Classification

```mermaid
flowchart TD
    I[import statement] --> R{relative<br/>level > 0?}
    R -->|yes| REL[Relative: ignored]
    R -->|no| S{in stdlib list<br/>or --stdlib?}
    S -->|yes| STD[Built-in]
    S -->|no| L{name found next to the file,<br/>in a parent up to root,<br/>in root/src or --src,<br/>or is the root package?}
    L -->|yes| LOC[Local]
    L -->|no| T[Third-party]
    T --> M[longest-prefix lookup<br/>in mapping table]
    M --> H{namespace<br/>google / azure?}
    H -->|yes| NS[derive google-cloud-x / azure-x-y]
    H -->|no| TOP[top-level name]
    M --> D[distribution]
    NS --> D
    TOP --> D
    D --> IG{in ignore list?}
    IG -->|yes| X[dropped]
    IG -->|no| OUTP[requirements entry]
```

## Lexer state machine

The lexer produces *logical lines* (indentation + tokens). Brackets and `\` continuations join physical lines.

```mermaid
stateDiagram-v2
    [*] --> LineStart
    LineStart --> LineStart: blank / comment line
    LineStart --> Tokens: measure indent
    Tokens --> Tokens: name, number, punctuation
    Tokens --> String: quote (or r/b/f prefix)
    String --> Tokens: closing quote
    Tokens --> Comment: #
    Comment --> Tokens: newline (depth > 0)
    Comment --> LineStart: newline (depth = 0) -> flush logical line
    Tokens --> LineStart: newline at bracket depth 0 -> flush
    Tokens --> Tokens: backslash continuation
    Tokens --> LineStart: recovery: column-0 import/def/class inside open bracket
    LineStart --> [*]: EOF
```

Each flushed logical line goes through `Extractor::process_line`:

```mermaid
flowchart TD
    L[logical line] --> POP[pop block frames with indent >= current]
    POP --> SPLIT[split on ';']
    SPLIT --> DYN[scan for __import__ / import_module literal]
    DYN --> HEAD{block header?<br/>if/try/except/def/class...}
    HEAD -->|ends with ':'| PUSH[push frame: Guard / TypeChecking / Other]
    HEAD -->|inline body| INL[collect imports of the body]
    HEAD -->|no| IMP{starts with<br/>import / from?}
    IMP -->|yes| EMIT[emit ImportStmt with context]
    IMP -->|no| SKIP[ignore]
```

## Data model

```mermaid
classDiagram
    class ImportStmt {
        +String module
        +usize level
        +usize line
        +ImportKind kind
        +Context context
    }
    class Context {
        +bool guarded
        +bool type_checking
    }
    class Analysis {
        +usize files_scanned
        +BTreeMap external
        +BTreeMap stdlib
        +BTreeMap local
        +Vec warnings
    }
    class Dependency {
        +String name
        +BTreeSet modules
        +Vec~Usage~ usages
        +bool optional
        +bool type_checking_only
        +bool dynamic_only
    }
    ImportStmt --> Context
    Analysis "1" o-- "*" Dependency
```

## Design decisions

- **Own lexer instead of a Python parser.** Full parsers reject invalid or old-syntax files; a lexer degrades gracefully, is much faster and removes a heavy dependency.
- **Static only.** No Python is started unless `--pin` is used.
- **Deterministic output.** Everything is stored in `BTreeMap`s and sorted, so repeated runs produce identical files (no timestamps in the header).
- **Parallelism where it matters.** Directory walking is sequential (I/O bound); parsing runs on a rayon pool and keeps input order.
- **Atomic writes.** A temp file in the same directory is renamed over the target.
- **Conservative heuristics.** "Guarded" means *inside try/except*; it is reported (`--annotate`, JSON) but never removes a package.

## Testing strategy

| Level | Where |
|-------|-------|
| Lexer and edge cases | `src/parser.rs` unit tests |
| Mapping, stdlib, requirements parsing, config, rendering | unit tests in each module |
| File discovery (venv, globs, notebooks) | `src/scan.rs` unit tests with temp dirs |
| Environment detection, `dist-info` parsing, import-name mapping | `src/venv.rs` unit tests with fake virtualenvs |
| Whole binary (exit codes, stdout/JSON, check, preserve) | `tests/cli.rs` |

## 👤 Author

[Hadi Cahyadi](mailto:cumulus13@gmail.com)


[![Buy Me a Coffee](https://www.buymeacoffee.com/assets/img/custom_images/orange_img.png)](https://www.buymeacoffee.com/cumulus13)

[![Donate via Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/cumulus13)

[Support me on Patreon](https://www.patreon.com/cumulus13)
