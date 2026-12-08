//! End-to-end tests that run the compiled `reqsleuth` binary.

use std::fs;
use std::path::Path;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_reqsleuth"))
}

fn write(dir: &Path, rel: &str, content: &str) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::Builder::new()
        .prefix("reqsleuth-")
        .tempdir()
        .unwrap();
    let p = dir.path();
    write(
        p,
        "main.py",
        "import os\nimport sys\nimport requests\nimport yaml\nimport helpers\nfrom . import sibling\n",
    );
    write(
        p,
        "helpers.py",
        "import numpy as np\nfrom collections import OrderedDict\n",
    );
    write(p, "pkg/__init__.py", "");
    write(
        p,
        "pkg/mod.py",
        "from pkg import util\nimport pkg.util\ntry:\n    import ujson\nexcept ImportError:\n    ujson = None\n",
    );
    dir
}

#[test]
fn generates_requirements_file() {
    let dir = project();
    let out = dir.path().join("out.txt");
    let status = bin()
        .arg(dir.path())
        .args(["-q", "--no-header", "-o"])
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(
        fs::read_to_string(out).unwrap(),
        "numpy\nPyYAML\nrequests\nujson\n"
    );
}

#[test]
fn json_goes_to_stdout_by_default() {
    let dir = project();
    let output = bin()
        .arg(dir.path())
        .args(["-q", "-f", "json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["external"]["requests"]["name"], "requests");
    assert_eq!(value["external"]["pyyaml"]["name"], "PyYAML");
    assert_eq!(value["external"]["ujson"]["optional"], true);
    assert!(value["stdlib"]["os"]["count"].is_number());
    assert!(value["local"]["helpers"]["count"].is_number());
    assert!(value["local"]["pkg"]["count"].is_number());
    assert!(value["external"].get("os").is_none());
}

#[test]
fn check_mode_reports_drift() {
    let dir = project();
    let req = dir.path().join("requirements.txt");

    fs::write(&req, "numpy\n").unwrap();
    let status = bin()
        .arg(dir.path())
        .args(["--check", "-q", "-o"])
        .arg(&req)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(1));

    fs::write(&req, "numpy\nPyYAML==6.0\nrequests>=2\nujson\n").unwrap();
    let status = bin()
        .arg(dir.path())
        .args(["--check", "-q", "-o"])
        .arg(&req)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0));

    fs::write(&req, "numpy\nPyYAML\nrequests\nujson\nblack\n").unwrap();
    let status = bin()
        .arg(dir.path())
        .args(["--check", "--strict", "-q", "-o"])
        .arg(&req)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(1));
}

#[test]
fn exclude_and_ignore() {
    let dir = project();
    write(dir.path(), "tests/test_a.py", "import pytest\n");

    let with = bin()
        .arg(dir.path())
        .args(["-q", "--no-header", "-o", "-"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&with.stdout).contains("pytest"));

    let without = bin()
        .arg(dir.path())
        .args(["-q", "--no-header", "-o", "-", "-e", "tests", "-i", "ujson"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&without.stdout);
    assert!(!text.contains("pytest"));
    assert!(!text.contains("ujson"));
    assert!(text.contains("requests"));
}

#[test]
fn preserve_keeps_existing_specifiers() {
    let dir = project();
    let req = dir.path().join("requirements.txt");
    fs::write(&req, "requests==2.31.0  # pinned\nunused==1.0\n").unwrap();
    let status = bin()
        .arg(dir.path())
        .args(["-q", "--no-header", "--preserve", "-o"])
        .arg(&req)
        .status()
        .unwrap();
    assert!(status.success());
    let text = fs::read_to_string(&req).unwrap();
    assert!(text.contains("requests==2.31.0\n"));
    assert!(!text.contains("unused"));
    assert!(text.contains("numpy\n"));
}

#[test]
fn custom_mapping_and_config_file() {
    let dir = project();
    write(
        dir.path(),
        ".reqsleuth.toml",
        "ignore = [\"ujson\"]\n[map]\nrequests = \"requests-custom\"\n",
    );
    let output = bin()
        .arg(dir.path())
        .args(["-q", "--no-header", "-o", "-", "-m", "numpy=numpy-custom"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("requests-custom"));
    assert!(text.contains("numpy-custom"));
    assert!(!text.contains("ujson"));
}

#[test]
fn notebooks_are_opt_in() {
    let dir = project();
    write(
        dir.path(),
        "analysis.ipynb",
        r#"{"cells":[{"cell_type":"code","source":["import seaborn\n"]}]}"#,
    );
    let off = bin()
        .arg(dir.path())
        .args(["-q", "-o", "-"])
        .output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&off.stdout).contains("seaborn"));
    let on = bin()
        .arg(dir.path())
        .args(["-q", "-o", "-", "--notebooks"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&on.stdout).contains("seaborn"));
}

#[test]
fn missing_path_is_an_error() {
    let status = bin()
        .arg("/definitely/not/here")
        .arg("-q")
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(2));
}

#[test]
fn completions_are_printed() {
    let output = bin().args(["--completions", "bash"]).output().unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("reqsleuth"));
}

#[test]
fn namespace_from_imports_are_resolved() {
    let dir = tempfile::Builder::new()
        .prefix("reqsleuth-")
        .tempdir()
        .unwrap();
    write(
        dir.path(),
        "cloud.py",
        "from google.cloud import storage, bigquery\nfrom azure.storage.blob import BlobClient\nfrom yaml import safe_load\n",
    );
    let output = bin()
        .arg(dir.path())
        .args(["-q", "--no-header", "-o", "-"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "azure-storage-blob\ngoogle-cloud-bigquery\ngoogle-cloud-storage\nPyYAML\n"
    );
}

#[test]
fn python2_fallback_imports_do_not_leak_into_requirements() {
    let dir = tempfile::Builder::new()
        .prefix("reqsleuth-")
        .tempdir()
        .unwrap();
    write(
        dir.path(),
        "compat.py",
        "import requests\ntry:\n    import urllib2\nexcept ImportError:\n    import urllib.request\n",
    );
    let output = bin()
        .arg(dir.path())
        .args(["-q", "--no-header", "-o", "-"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "requests\n");
}
