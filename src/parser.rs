//! Import extraction from Python source code.
//!
//! Instead of pulling in a full Python parser, this module uses a small,
//! purpose-built lexer. It is tolerant of syntax errors, Python 2 code and
//! partial files, which matters when scanning real-world repositories.
//!
//! What the lexer understands:
//!
//! * comments, single/double/triple-quoted strings (with prefixes),
//! * line continuations (`\`) and bracketed multi-line statements,
//! * `;` separated statements and one-line compound statements
//!   (`if x: import y`),
//! * block context via indentation: `try/except` (optional imports) and
//!   `if TYPE_CHECKING:` (typing-only imports),
//! * dynamic imports with a string literal argument
//!   (`__import__("x")`, `importlib.import_module("x")`).

use crate::model::{Context, ImportKind, ImportStmt};

/// Options controlling extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractOptions {
    /// Also report `__import__("x")` / `import_module("x")` calls.
    pub dynamic: bool,
}

impl Default for ExtractOptions {
    fn default() -> Self {
        Self { dynamic: true }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind<'a> {
    Name(&'a str),
    Str(&'a str),
    Punct(u8),
    Other,
}

#[derive(Debug, Clone, Copy)]
struct Tok<'a> {
    kind: Kind<'a>,
    line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    Guard,
    TypeChecking,
    Other,
}

fn apply_block(block: Block, ctx: &mut Context) {
    match block {
        Block::Guard => ctx.guarded = true,
        Block::TypeChecking => ctx.type_checking = true,
        Block::Other => {}
    }
}

fn kind_at<'a>(toks: &[Tok<'a>], i: usize) -> Option<Kind<'a>> {
    toks.get(i).map(|t| t.kind)
}

fn is_block_keyword(word: &str) -> bool {
    matches!(
        word,
        "if" | "elif"
            | "else"
            | "try"
            | "except"
            | "finally"
            | "with"
            | "for"
            | "while"
            | "def"
            | "class"
    )
}

fn classify_block(word: &str, cond: &[Tok<'_>]) -> Block {
    match word {
        "try" | "except" => Block::Guard,
        "if" | "elif" => {
            let negated = matches!(cond.first().map(|t| t.kind), Some(Kind::Name("not")));
            let mentions = cond
                .iter()
                .any(|t| matches!(t.kind, Kind::Name("TYPE_CHECKING")));
            if mentions && !negated {
                Block::TypeChecking
            } else {
                Block::Other
            }
        }
        _ => Block::Other,
    }
}

/// Finds the `:` that terminates a compound statement header.
fn find_header_colon(stmt: &[Tok<'_>], start: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (idx, tok) in stmt.iter().enumerate().skip(start) {
        match tok.kind {
            Kind::Punct(b'(' | b'[' | b'{') => depth += 1,
            Kind::Punct(b')' | b']' | b'}') => depth -= 1,
            Kind::Punct(b':') if depth <= 0 => {
                // Skip the walrus operator `:=`.
                if !matches!(kind_at(stmt, idx + 1), Some(Kind::Punct(b'='))) {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

/// Reads `name(.name)*` starting at `i`; returns the dotted path and the next index.
fn read_dotted(stmt: &[Tok<'_>], mut i: usize) -> Option<(String, usize)> {
    let mut path = match kind_at(stmt, i) {
        Some(Kind::Name(n)) => n.to_string(),
        _ => return None,
    };
    i += 1;
    while matches!(kind_at(stmt, i), Some(Kind::Punct(b'.'))) {
        match kind_at(stmt, i + 1) {
            Some(Kind::Name(n)) => {
                path.push('.');
                path.push_str(n);
                i += 2;
            }
            _ => break,
        }
    }
    Some((path, i))
}

/// Reads the names after `import` in `from x import a, b as c` / `(a, b,)`.
///
/// A `*` yields an empty list.
fn read_imported_names(stmt: &[Tok<'_>], mut i: usize) -> Vec<String> {
    let mut names = Vec::new();
    if matches!(kind_at(stmt, i), Some(Kind::Punct(b'('))) {
        i += 1;
    }
    while let Some(Kind::Name(name)) = kind_at(stmt, i) {
        names.push(name.to_string());
        i += 1;
        if matches!(kind_at(stmt, i), Some(Kind::Name("as"))) {
            i += 2;
        }
        if matches!(kind_at(stmt, i), Some(Kind::Punct(b','))) {
            i += 1;
        } else {
            break;
        }
    }
    names
}

fn is_valid_module_path(s: &str) -> bool {
    !s.is_empty()
        && s.split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || c == '_'))
}

struct Extractor {
    opts: ExtractOptions,
    stack: Vec<(usize, Block)>,
    out: Vec<ImportStmt>,
}

impl Extractor {
    fn line_context(&self) -> Context {
        let mut ctx = Context::default();
        for (_, block) in &self.stack {
            apply_block(*block, &mut ctx);
        }
        ctx
    }

    fn process_line(&mut self, indent: usize, toks: &[Tok<'_>]) {
        while let Some(&(frame_indent, _)) = self.stack.last() {
            if frame_indent >= indent {
                self.stack.pop();
            } else {
                break;
            }
        }
        let ctx = self.line_context();
        for stmt in toks.split(|t| matches!(t.kind, Kind::Punct(b';'))) {
            if !stmt.is_empty() {
                self.process_statement(indent, stmt, ctx);
            }
        }
    }

    fn process_statement(&mut self, indent: usize, stmt: &[Tok<'_>], ctx: Context) {
        if self.opts.dynamic {
            self.scan_dynamic(stmt, ctx);
        }

        let (skip, head) = match stmt[0].kind {
            Kind::Name("async") if stmt.len() > 1 => (1usize, stmt[1].kind),
            other => (0usize, other),
        };

        if let Kind::Name(word) = head {
            if is_block_keyword(word) {
                if let Some(colon) = find_header_colon(stmt, skip + 1) {
                    let cond = &stmt[skip + 1..colon];
                    let block = classify_block(word, cond);
                    let rest = &stmt[colon + 1..];
                    if rest.is_empty() {
                        self.stack.push((indent, block));
                    } else {
                        let mut inner = ctx;
                        apply_block(block, &mut inner);
                        self.collect_imports(rest, inner);
                    }
                    return;
                }
            }
        }
        self.collect_imports(stmt, ctx);
    }

    fn collect_imports(&mut self, stmt: &[Tok<'_>], ctx: Context) {
        match stmt[0].kind {
            Kind::Name("import") => self.parse_import(stmt, ctx),
            Kind::Name("from") => self.parse_from(stmt, ctx),
            _ => {}
        }
    }

    fn parse_import(&mut self, stmt: &[Tok<'_>], ctx: Context) {
        let line = stmt[0].line;
        let mut i = 1;
        while let Some((module, next)) = read_dotted(stmt, i) {
            self.out.push(ImportStmt {
                module,
                level: 0,
                line,
                names: Vec::new(),
                kind: ImportKind::Import,
                context: ctx,
            });
            i = next;
            if matches!(kind_at(stmt, i), Some(Kind::Name("as"))) {
                i += 2;
            }
            if matches!(kind_at(stmt, i), Some(Kind::Punct(b','))) {
                i += 1;
            } else {
                break;
            }
        }
    }

    fn parse_from(&mut self, stmt: &[Tok<'_>], ctx: Context) {
        let line = stmt[0].line;
        let mut i = 1;
        let mut level = 0usize;
        while matches!(kind_at(stmt, i), Some(Kind::Punct(b'.'))) {
            level += 1;
            i += 1;
        }
        let (module, next) = if matches!(kind_at(stmt, i), Some(Kind::Name("import"))) {
            (String::new(), i)
        } else {
            match read_dotted(stmt, i) {
                Some(found) => found,
                None => return,
            }
        };
        if !matches!(kind_at(stmt, next), Some(Kind::Name("import"))) {
            return;
        }
        if module.is_empty() && level == 0 {
            return;
        }
        let names = read_imported_names(stmt, next + 1);
        self.out.push(ImportStmt {
            module,
            level,
            line,
            names,
            kind: ImportKind::From,
            context: ctx,
        });
    }

    fn scan_dynamic(&mut self, stmt: &[Tok<'_>], ctx: Context) {
        for w in stmt.windows(3) {
            if let (Kind::Name(func), Kind::Punct(b'('), Kind::Str(arg)) =
                (w[0].kind, w[1].kind, w[2].kind)
            {
                if (func == "__import__" || func == "import_module") && is_valid_module_path(arg) {
                    self.out.push(ImportStmt {
                        module: arg.to_string(),
                        level: 0,
                        line: w[0].line,
                        names: Vec::new(),
                        kind: ImportKind::Dynamic,
                        context: ctx,
                    });
                }
            }
        }
    }
}

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c >= 0x80
}

fn is_ident_continue(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

fn is_string_prefix(word: &str) -> bool {
    word.len() <= 2
        && matches!(
            word.to_ascii_lowercase().as_str(),
            "r" | "u" | "b" | "f" | "br" | "rb" | "fr" | "rf"
        )
}

struct StrScan {
    content_start: usize,
    content_end: usize,
    end: usize,
    newlines: usize,
    has_escape: bool,
    terminated: bool,
}

/// Scans a string literal whose opening quote is at `start`.
fn scan_string(b: &[u8], start: usize) -> StrScan {
    let n = b.len();
    let quote = b[start];
    let triple = start + 2 < n && b[start + 1] == quote && b[start + 2] == quote;
    let open = if triple { 3 } else { 1 };
    let content_start = start + open;
    let mut i = content_start;
    let mut newlines = 0usize;
    let mut has_escape = false;

    loop {
        if i >= n {
            return StrScan {
                content_start,
                content_end: n,
                end: n,
                newlines,
                has_escape,
                terminated: false,
            };
        }
        let c = b[i];
        if c == b'\\' {
            has_escape = true;
            if i + 1 < n && b[i + 1] == b'\n' {
                newlines += 1;
                i += 2;
            } else if i + 2 < n && b[i + 1] == b'\r' && b[i + 2] == b'\n' {
                newlines += 1;
                i += 3;
            } else {
                i += 2;
            }
            continue;
        }
        if c == b'\n' {
            if triple {
                newlines += 1;
                i += 1;
                continue;
            }
            return StrScan {
                content_start,
                content_end: i,
                end: i,
                newlines,
                has_escape,
                terminated: false,
            };
        }
        if c == quote {
            if !triple {
                return StrScan {
                    content_start,
                    content_end: i,
                    end: i + 1,
                    newlines,
                    has_escape,
                    terminated: true,
                };
            }
            if i + 2 < n && b[i + 1] == quote && b[i + 2] == quote {
                return StrScan {
                    content_start,
                    content_end: i,
                    end: i + 3,
                    newlines,
                    has_escape,
                    terminated: true,
                };
            }
        }
        i += 1;
    }
}

/// Error-recovery heuristic: a column-0 `import`/`from`/`def`/`class` inside an
/// unbalanced bracket means the bracket was never closed.
fn starts_toplevel_stmt(b: &[u8], i: usize) -> bool {
    const STARTS: [&[u8]; 4] = [b"import ", b"from ", b"def ", b"class "];
    STARTS.iter().any(|p| b[i..].starts_with(p))
}

/// Extracts every import statement from `source`.
///
/// The function never fails: malformed input simply yields fewer results.
pub fn extract_imports(source: &str, opts: ExtractOptions) -> Vec<ImportStmt> {
    let src = source.strip_prefix('\u{feff}').unwrap_or(source);
    let b = src.as_bytes();
    let n = b.len();

    let mut ex = Extractor {
        opts,
        stack: Vec::new(),
        out: Vec::new(),
    };
    let mut toks: Vec<Tok<'_>> = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut depth = 0i32;
    let mut at_line_start = true;
    let mut indent = 0usize;

    while i < n {
        if at_line_start {
            let mut col = 0usize;
            while i < n {
                match b[i] {
                    b' ' => col += 1,
                    b'\t' => col = (col / 8 + 1) * 8,
                    0x0c => col = 0,
                    b'\r' => {}
                    _ => break,
                }
                i += 1;
            }
            if i >= n {
                break;
            }
            match b[i] {
                b'\n' => {
                    line += 1;
                    i += 1;
                    continue;
                }
                b'#' => {
                    while i < n && b[i] != b'\n' {
                        i += 1;
                    }
                    continue;
                }
                _ => {}
            }
            indent = col;
            at_line_start = false;
        }

        let c = b[i];
        match c {
            b'\n' => {
                i += 1;
                line += 1;
                if depth > 0 && starts_toplevel_stmt(b, i) {
                    depth = 0;
                }
                if depth == 0 {
                    if !toks.is_empty() {
                        ex.process_line(indent, &toks);
                        toks.clear();
                    }
                    at_line_start = true;
                }
            }
            b' ' | b'\t' | b'\r' | 0x0c => i += 1,
            b'#' => {
                while i < n && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'\\' => {
                i += 1;
                if i < n && b[i] == b'\r' {
                    i += 1;
                }
                if i < n && b[i] == b'\n' {
                    i += 1;
                    line += 1;
                }
            }
            b'"' | b'\'' => {
                let s = scan_string(b, i);
                let kind = if s.terminated && !s.has_escape && s.newlines == 0 {
                    Kind::Str(&src[s.content_start..s.content_end])
                } else {
                    Kind::Other
                };
                toks.push(Tok { kind, line });
                line += s.newlines;
                i = s.end;
            }
            b'(' | b'[' | b'{' => {
                depth += 1;
                toks.push(Tok {
                    kind: Kind::Punct(c),
                    line,
                });
                i += 1;
            }
            b')' | b']' | b'}' => {
                depth = (depth - 1).max(0);
                toks.push(Tok {
                    kind: Kind::Punct(c),
                    line,
                });
                i += 1;
            }
            c if is_ident_start(c) => {
                let start = i;
                i += 1;
                while i < n && is_ident_continue(b[i]) {
                    i += 1;
                }
                let word = &src[start..i];
                if i < n && (b[i] == b'"' || b[i] == b'\'') && is_string_prefix(word) {
                    let lower = word.to_ascii_lowercase();
                    let literal = !lower.contains('f') && !lower.contains('b');
                    let s = scan_string(b, i);
                    let kind = if literal && s.terminated && !s.has_escape && s.newlines == 0 {
                        Kind::Str(&src[s.content_start..s.content_end])
                    } else {
                        Kind::Other
                    };
                    toks.push(Tok { kind, line });
                    line += s.newlines;
                    i = s.end;
                } else {
                    toks.push(Tok {
                        kind: Kind::Name(word),
                        line,
                    });
                }
            }
            c if c.is_ascii_digit() => {
                i += 1;
                while i < n && (is_ident_continue(b[i]) || b[i] == b'.') {
                    i += 1;
                }
                toks.push(Tok {
                    kind: Kind::Other,
                    line,
                });
            }
            _ => {
                toks.push(Tok {
                    kind: Kind::Punct(c),
                    line,
                });
                i += 1;
            }
        }
    }

    if !toks.is_empty() {
        ex.process_line(indent, &toks);
    }
    ex.out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mods(src: &str) -> Vec<String> {
        extract_imports(src, ExtractOptions::default())
            .into_iter()
            .map(|s| s.module)
            .collect()
    }

    #[test]
    fn plain_imports() {
        assert_eq!(
            mods("import os, sys\nimport numpy as np\n"),
            ["os", "sys", "numpy"]
        );
    }

    #[test]
    fn dotted_and_aliased() {
        assert_eq!(mods("import a.b.c as d, e.f\n"), ["a.b.c", "e.f"]);
    }

    #[test]
    fn from_imports_and_relative() {
        let got = extract_imports(
            "from a.b import (c,\n    d)\nfrom . import x\nfrom ..p import y\n",
            ExtractOptions::default(),
        );
        let summary: Vec<(String, usize)> = got.into_iter().map(|s| (s.module, s.level)).collect();
        assert_eq!(
            summary,
            [
                ("a.b".to_string(), 0),
                (String::new(), 1),
                ("p".to_string(), 2)
            ]
        );
    }

    #[test]
    fn from_import_names_are_collected() {
        let got = extract_imports(
            "from google.cloud import storage, bigquery as bq\nfrom a import (x,\n  y,\n)\nfrom b import *\nimport c\n",
            ExtractOptions::default(),
        );
        assert_eq!(got[0].names, ["storage", "bigquery"]);
        assert_eq!(got[1].names, ["x", "y"]);
        assert!(got[2].names.is_empty());
        assert!(got[3].names.is_empty());
    }

    #[test]
    fn ignores_comments_and_strings() {
        let src = "x = \"import fake\"\n# import nope\n'''\nimport hidden\n'''\nimport real\n";
        assert_eq!(mods(src), ["real"]);
    }

    #[test]
    fn line_numbers() {
        let got = extract_imports("import a\n\nimport b\n", ExtractOptions::default());
        assert_eq!(got[0].line, 1);
        assert_eq!(got[1].line, 3);
    }

    #[test]
    fn try_except_is_guarded() {
        let src =
            "try:\n    import ujson as json\nexcept ImportError:\n    import json\nimport yaml\n";
        let got = extract_imports(src, ExtractOptions::default());
        assert!(got[0].context.guarded);
        assert!(got[1].context.guarded);
        assert!(!got[2].context.guarded);
    }

    #[test]
    fn type_checking_block() {
        let src = "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    import pandas\nimport numpy\n";
        let got = extract_imports(src, ExtractOptions::default());
        let pandas = got.iter().find(|s| s.module == "pandas").unwrap();
        let numpy = got.iter().find(|s| s.module == "numpy").unwrap();
        assert!(pandas.context.type_checking);
        assert!(!numpy.context.type_checking);
    }

    #[test]
    fn inline_compound_and_semicolons() {
        assert_eq!(mods("if x: import foo; import bar\n"), ["foo", "bar"]);
    }

    #[test]
    fn dynamic_imports() {
        let got = extract_imports(
            "m = importlib.import_module(\"yaml\")\n__import__('requests')\nimport_module(name)\n",
            ExtractOptions::default(),
        );
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|s| s.kind == ImportKind::Dynamic));
        assert_eq!(got[0].module, "yaml");
        assert_eq!(got[1].module, "requests");
    }

    #[test]
    fn dynamic_can_be_disabled() {
        let got = extract_imports(
            "__import__('requests')\n",
            ExtractOptions { dynamic: false },
        );
        assert!(got.is_empty());
    }

    #[test]
    fn line_continuation_and_crlf() {
        assert_eq!(mods("import a, \\\n    b\r\nimport c\r\n"), ["a", "b", "c"]);
    }

    #[test]
    fn future_import_is_reported() {
        assert_eq!(mods("from __future__ import annotations\n"), ["__future__"]);
    }

    #[test]
    fn nested_function_imports_are_found() {
        assert_eq!(mods("def f():\n    import lazy_mod\n"), ["lazy_mod"]);
    }

    #[test]
    fn unbalanced_bracket_recovers() {
        assert_eq!(mods("x = (1,\nimport good\n"), ["good"]);
    }

    #[test]
    fn bom_and_unicode_do_not_panic() {
        let src = "\u{feff}# café\nimport ünï\nx = 'héllo'\nimport os\n";
        assert_eq!(mods(src), ["ünï", "os"]);
    }

    #[test]
    fn garbage_does_not_panic() {
        let _ = mods("\"\"\"unterminated\nimport x");
        let _ = mods("from\nimport\n((((");
        let _ = mods("\\");
    }
}
