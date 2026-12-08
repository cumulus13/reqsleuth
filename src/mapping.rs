//! Mapping from *import names* to *PyPI distribution names*.
//!
//! The name used in `import x` frequently differs from the name you `pip
//! install` (`import yaml` → `PyYAML`). This module ships a curated table and a
//! few heuristics for namespace packages (`google.cloud.*`, `azure.*`).
//! Users can extend or override it with `--map IMPORT=DIST` or the `[map]`
//! table of the configuration file.

use std::collections::HashMap;

/// Built-in `(import path, distribution)` pairs. Keys may be dotted; the
/// longest matching prefix wins.
const BUILTIN: &[(&str, &str)] = &[
    ("PIL", "Pillow"),
    ("cv2", "opencv-python"),
    ("yaml", "PyYAML"),
    ("ruamel.yaml", "ruamel.yaml"),
    ("sklearn", "scikit-learn"),
    ("skimage", "scikit-image"),
    ("bs4", "beautifulsoup4"),
    ("dateutil", "python-dateutil"),
    ("dotenv", "python-dotenv"),
    ("jwt", "PyJWT"),
    ("jose", "python-jose"),
    ("serial", "pyserial"),
    ("usb", "pyusb"),
    ("OpenSSL", "pyOpenSSL"),
    ("Crypto", "pycryptodome"),
    ("Cryptodome", "pycryptodomex"),
    ("nacl", "PyNaCl"),
    ("attr", "attrs"),
    ("git", "GitPython"),
    ("magic", "python-magic"),
    ("MySQLdb", "mysqlclient"),
    ("psycopg2", "psycopg2-binary"),
    ("pymysql", "PyMySQL"),
    ("bson", "pymongo"),
    ("gi", "PyGObject"),
    ("docx", "python-docx"),
    ("pptx", "python-pptx"),
    ("fitz", "PyMuPDF"),
    ("zmq", "pyzmq"),
    ("wx", "wxPython"),
    ("Xlib", "python-xlib"),
    ("telegram", "python-telegram-bot"),
    ("discord", "discord.py"),
    ("slugify", "python-slugify"),
    ("sentry_sdk", "sentry-sdk"),
    ("rest_framework", "djangorestframework"),
    ("socks", "PySocks"),
    ("grpc", "grpcio"),
    ("grpc_tools", "grpcio-tools"),
    ("pkg_resources", "setuptools"),
    ("websocket", "websocket-client"),
    ("socketio", "python-socketio"),
    ("engineio", "python-engineio"),
    ("kafka", "kafka-python"),
    ("confluent_kafka", "confluent-kafka"),
    ("jenkins", "python-jenkins"),
    ("ldap", "python-ldap"),
    ("xlsxwriter", "XlsxWriter"),
    ("pydantic_settings", "pydantic-settings"),
    ("mpl_toolkits", "matplotlib"),
    ("pylab", "matplotlib"),
    ("markdown", "Markdown"),
    ("jinja2", "Jinja2"),
    ("werkzeug", "Werkzeug"),
    ("markupsafe", "MarkupSafe"),
    ("flask", "Flask"),
    ("flask_cors", "Flask-Cors"),
    ("flask_sqlalchemy", "Flask-SQLAlchemy"),
    ("flask_login", "Flask-Login"),
    ("flask_migrate", "Flask-Migrate"),
    ("flask_wtf", "Flask-WTF"),
    ("flask_restful", "Flask-RESTful"),
    ("flask_socketio", "Flask-SocketIO"),
    ("flask_mail", "Flask-Mail"),
    ("sqlalchemy", "SQLAlchemy"),
    ("pygments", "Pygments"),
    ("sphinx", "Sphinx"),
    ("pyaudio", "PyAudio"),
    ("win32api", "pywin32"),
    ("win32con", "pywin32"),
    ("win32gui", "pywin32"),
    ("win32com", "pywin32"),
    ("win32file", "pywin32"),
    ("win32process", "pywin32"),
    ("win32service", "pywin32"),
    ("win32serviceutil", "pywin32"),
    ("win32event", "pywin32"),
    ("pythoncom", "pywin32"),
    ("pywintypes", "pywin32"),
    ("google.protobuf", "protobuf"),
    ("google.auth", "google-auth"),
    ("google.oauth2", "google-auth"),
    ("google.generativeai", "google-generativeai"),
    ("google.genai", "google-genai"),
    ("googleapiclient", "google-api-python-client"),
    ("zope.interface", "zope.interface"),
    ("_pytest", "pytest"),
];

/// Top-level names that are shared by many distributions (namespace packages).
/// For these, the imported names of `from x import y` take part in resolution.
const NAMESPACE_TOPS: &[&str] = &["google", "azure"];

/// Lookup table from import paths to distribution names.
#[derive(Debug, Clone)]
pub struct DistMap {
    entries: HashMap<String, String>,
}

impl Default for DistMap {
    fn default() -> Self {
        Self::builtin()
    }
}

impl DistMap {
    /// Creates a map pre-populated with the built-in table.
    pub fn builtin() -> Self {
        Self {
            entries: BUILTIN
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
        }
    }

    /// Adds or overrides a mapping (`import_path` may be dotted).
    pub fn insert(&mut self, import_path: impl Into<String>, dist: impl Into<String>) {
        self.entries.insert(import_path.into(), dist.into());
    }

    /// Resolves a dotted module path to a distribution name.
    ///
    /// The longest matching prefix in the table wins; otherwise namespace
    /// heuristics apply; otherwise the top-level import name is returned.
    pub fn resolve(&self, module: &str) -> String {
        let parts: Vec<&str> = module.split('.').collect();
        for len in (1..=parts.len()).rev() {
            let key = parts[..len].join(".");
            if let Some(dist) = self.entries.get(&key) {
                return dist.clone();
            }
        }
        namespace_heuristic(&parts).unwrap_or_else(|| parts[0].to_string())
    }
}

impl DistMap {
    /// Resolves an import statement to `(module path, distribution)` pairs.
    ///
    /// For namespace packages (`google`, `azure`) every name of
    /// `from google.cloud import storage, bigquery` is resolved on its own
    /// (`google.cloud.storage` → `google-cloud-storage`). All other imports yield
    /// exactly one pair.
    pub fn resolve_import(&self, module: &str, names: &[String]) -> Vec<(String, String)> {
        let top = module.split('.').next().unwrap_or("");
        if NAMESPACE_TOPS.contains(&top) && !names.is_empty() {
            let mut out: Vec<(String, String)> = Vec::new();
            for name in names {
                let full = format!("{module}.{name}");
                let dist = self.resolve(&full);
                if !out.iter().any(|(_, existing)| *existing == dist) {
                    out.push((full, dist));
                }
            }
            return out;
        }
        vec![(module.to_string(), self.resolve(module))]
    }
}

fn hyphenate(s: &str) -> String {
    s.replace('_', "-")
}

fn namespace_heuristic(parts: &[&str]) -> Option<String> {
    match parts {
        ["google", "cloud", service, ..] => Some(format!("google-cloud-{}", hyphenate(service))),
        ["azure", "storage" | "keyvault" | "mgmt" | "ai" | "monitor", sub, ..] => {
            Some(format!("azure-{}-{}", parts[1], hyphenate(sub)))
        }
        ["azure", sub, ..] => Some(format!("azure-{}", hyphenate(sub))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_mappings() {
        let m = DistMap::builtin();
        assert_eq!(m.resolve("yaml"), "PyYAML");
        assert_eq!(m.resolve("PIL.Image"), "Pillow");
        assert_eq!(m.resolve("cv2"), "opencv-python");
        assert_eq!(m.resolve("sklearn.ensemble"), "scikit-learn");
    }

    #[test]
    fn unknown_falls_back_to_top_level() {
        let m = DistMap::builtin();
        assert_eq!(m.resolve("requests.adapters"), "requests");
    }

    #[test]
    fn longest_prefix_wins() {
        let m = DistMap::builtin();
        assert_eq!(m.resolve("google.protobuf.message"), "protobuf");
        assert_eq!(m.resolve("google.auth.transport"), "google-auth");
    }

    #[test]
    fn namespace_heuristics() {
        let m = DistMap::builtin();
        assert_eq!(m.resolve("google.cloud.storage"), "google-cloud-storage");
        assert_eq!(
            m.resolve("google.cloud.secret_manager"),
            "google-cloud-secret-manager"
        );
        assert_eq!(m.resolve("azure.storage.blob"), "azure-storage-blob");
        assert_eq!(m.resolve("azure.identity"), "azure-identity");
    }

    #[test]
    fn from_import_of_namespace_packages_uses_imported_names() {
        let m = DistMap::builtin();
        let names = vec!["storage".to_string(), "bigquery".to_string()];
        let got = m.resolve_import("google.cloud", &names);
        let dists: Vec<&str> = got.iter().map(|(_, d)| d.as_str()).collect();
        assert_eq!(dists, ["google-cloud-storage", "google-cloud-bigquery"]);

        let got = m.resolve_import(
            "azure.storage.blob",
            &["BlobClient".to_string(), "ContainerClient".to_string()],
        );
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].1, "azure-storage-blob");

        let got = m.resolve_import("google", &["protobuf".to_string()]);
        assert_eq!(got[0].1, "protobuf");
    }

    #[test]
    fn regular_packages_ignore_imported_names() {
        let m = DistMap::builtin();
        let got = m.resolve_import("yaml", &["safe_load".to_string()]);
        assert_eq!(got, [("yaml".to_string(), "PyYAML".to_string())]);
    }

    #[test]
    fn overrides_take_precedence() {
        let mut m = DistMap::builtin();
        m.insert("yaml", "ruamel.yaml");
        assert_eq!(m.resolve("yaml"), "ruamel.yaml");
    }
}
