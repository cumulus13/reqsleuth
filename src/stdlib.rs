//! Names of Python standard-library (built-in) top-level modules.
//!
//! The list is the union of CPython 3.8 – 3.14 so that code written for older
//! interpreters (`distutils`, `imp`, `asyncore`, …) is still classified
//! correctly. Use `--stdlib NAME` to extend it at runtime.

use std::collections::HashSet;
use std::sync::LazyLock;

/// All known standard-library top-level module names.
#[rustfmt::skip]
pub const STDLIB_MODULES: &[&str] = &[
    "__future__", "__main__", "_collections_abc", "_thread", "_typeshed", "abc", "aifc",
    "annotationlib", "antigravity", "argparse", "array", "ast", "asynchat", "asyncio", "asyncore",
    "atexit", "audioop", "base64", "bdb", "binascii", "binhex", "bisect", "builtins", "bz2",
    "cProfile", "calendar", "cgi", "cgitb", "chunk", "cmath", "cmd", "code", "codecs", "codeop",
    "collections", "colorsys", "compileall", "compression", "concurrent", "configparser",
    "contextlib", "contextvars", "copy", "copyreg", "crypt", "csv", "ctypes", "curses",
    "dataclasses", "datetime", "dbm", "decimal", "difflib", "dis", "distutils", "doctest", "email",
    "encodings", "ensurepip", "enum", "errno", "faulthandler", "fcntl", "filecmp", "fileinput",
    "fnmatch", "formatter", "fractions", "ftplib", "functools", "gc", "genericpath", "getopt",
    "getpass", "gettext", "glob", "graphlib", "grp", "gzip", "hashlib", "heapq", "hmac", "html",
    "http", "idlelib", "imaplib", "imghdr", "imp", "importlib", "inspect", "io", "ipaddress",
    "itertools", "json", "keyword", "lib2to3", "linecache", "locale", "logging", "lzma", "mailbox",
    "mailcap", "marshal", "math", "mimetypes", "mmap", "modulefinder", "msilib", "msvcrt",
    "multiprocessing", "netrc", "nis", "nntplib", "nt", "ntpath", "nturl2path", "numbers",
    "opcode", "operator", "optparse", "os", "ossaudiodev", "pathlib", "pdb", "pickle",
    "pickletools", "pipes", "pkgutil", "platform", "plistlib", "poplib", "posix", "posixpath",
    "pprint", "profile", "pstats", "pty", "pwd", "py_compile", "pyclbr", "pydoc", "pydoc_data",
    "pyexpat", "queue", "quopri", "random", "re", "readline", "reprlib", "resource", "rlcompleter",
    "runpy", "sched", "secrets", "select", "selectors", "shelve", "shlex", "shutil", "signal",
    "site", "smtpd", "smtplib", "sndhdr", "socket", "socketserver", "spwd", "sqlite3",
    "sre_compile", "sre_constants", "sre_parse", "ssl", "stat", "statistics", "string",
    "stringprep", "struct", "subprocess", "sunau", "symtable", "sys", "sysconfig", "syslog",
    "tabnanny", "tarfile", "telnetlib", "tempfile", "termios", "textwrap", "this", "threading",
    "time", "timeit", "tkinter", "token", "tokenize", "tomllib", "trace", "traceback",
    "tracemalloc", "tty", "turtle", "turtledemo", "types", "typing", "unicodedata", "unittest",
    "urllib", "uu", "uuid", "venv", "warnings", "wave", "weakref", "webbrowser", "winreg",
    "winsound", "wsgiref", "xdrlib", "xml", "xmlrpc", "zipapp", "zipfile", "zipimport", "zlib",
    "zoneinfo",
];

/// Python 2 standard-library names that no longer exist in Python 3.
///
/// They typically appear in `try: import urllib2 / except ImportError:` fallbacks.
/// They are only treated as built-in when no local module has the same name.
#[rustfmt::skip]
pub const LEGACY_PY2_MODULES: &[&str] = &[
    "BaseHTTPServer", "CGIHTTPServer", "ConfigParser", "Cookie", "HTMLParser", "Queue",
    "ScrolledText", "SimpleHTTPServer", "SimpleXMLRPCServer", "SocketServer", "StringIO",
    "Tkconstants", "Tkinter", "UserDict", "UserList", "UserString", "__builtin__", "_winreg",
    "anydbm", "cPickle", "cStringIO", "cookielib", "copy_reg", "dummy_thread",
    "dummy_threading", "htmlentitydefs", "httplib", "tkColorChooser", "tkFileDialog", "tkFont",
    "tkMessageBox", "tkSimpleDialog", "urllib2", "urlparse", "xmlrpclib",
];

static STDLIB: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| STDLIB_MODULES.iter().copied().collect());

/// Returns `true` for Python 2-only standard-library module names.
pub fn is_legacy_py2(top_level: &str) -> bool {
    LEGACY_PY2_MODULES.contains(&top_level)
}

/// Returns `true` when `top_level` is a standard-library module name.
pub fn is_stdlib(top_level: &str) -> bool {
    STDLIB.contains(top_level)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_stdlib() {
        for name in [
            "os",
            "sys",
            "json",
            "asyncio",
            "__future__",
            "tomllib",
            "distutils",
        ] {
            assert!(is_stdlib(name), "{name} should be stdlib");
        }
    }

    #[test]
    fn rejects_third_party() {
        for name in ["numpy", "requests", "yaml", "typing_extensions", "six"] {
            assert!(!is_stdlib(name), "{name} should not be stdlib");
        }
    }

    #[test]
    fn legacy_names_are_separate() {
        assert!(is_legacy_py2("urllib2"));
        assert!(!is_stdlib("urllib2"));
        assert!(!is_legacy_py2("os"));
        assert!(LEGACY_PY2_MODULES.iter().all(|m| !is_stdlib(m)));
    }

    #[test]
    fn list_has_no_duplicates() {
        let set: HashSet<_> = STDLIB_MODULES.iter().collect();
        assert_eq!(set.len(), STDLIB_MODULES.len());
    }
}
