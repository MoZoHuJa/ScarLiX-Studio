//! Shared validation helpers. Error strings are stable, user-facing
//! messages with a field path prefix, mirroring the JSON Schemas in
//! `schemas/` and the bootstrap fixture validator.

use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationError {
    pub path: String,
    pub message: String,
}

impl ValidationError {
    pub fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

impl std::error::Error for ValidationError {}

/// `major.minor.patch`, digits only.
pub fn is_semver(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// SUDP format version: semver with major == 1. Unsupported majors are
/// rejected; compatible minors are accepted (guide section 6.5).
pub fn is_supported_sudp_version(v: &str) -> bool {
    is_semver(v) && v.starts_with("1.")
}

/// Reverse-domain identifier, e.g. `org.example.midnight-theme`.
pub fn is_reverse_id(id: &str) -> bool {
    let labels: Vec<&str> = id.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                && !l.starts_with('-')
                && !l.ends_with('-')
        })
}

/// Project-relative path: no absolute paths, no Windows drive, no
/// backslashes, no `..` traversal (guide section 18.2).
pub fn is_safe_relative_path(p: &str) -> bool {
    if p.is_empty() || p.starts_with('/') || p.contains('\\') {
        return false;
    }
    let bytes = p.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return false;
    }
    !p.split('/').any(|seg| seg == "..")
}

/// `#RRGGBB` or `#RRGGBBAA` sRGB hex color.
pub fn is_hex_color(c: &str) -> bool {
    let Some(hex) = c.strip_prefix('#') else {
        return false;
    };
    (hex.len() == 6 || hex.len() == 8) && hex.chars().all(|ch| ch.is_ascii_hexdigit())
}

const SECRET_KEYS: &[&str] = &[
    "apikey",
    "api-key",
    "api_key",
    "accesstoken",
    "access-token",
    "access_token",
    "authtoken",
    "auth-token",
    "auth_token",
    "password",
    "secret",
    "privatekey",
    "private-key",
    "private_key",
];

/// Secrets must never be stored in a project file (guide section 6.1).
/// Scans raw JSON so unknown/extension fields are covered too.
pub fn scan_secrets(value: &serde_json::Value, path: &str, errors: &mut Vec<ValidationError>) {
    match value {
        serde_json::Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                scan_secrets(item, &format!("{path}[{i}]"), errors);
            }
        }
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                if SECRET_KEYS.contains(&k.to_ascii_lowercase().as_str()) {
                    errors.push(ValidationError::new(
                        format!("{path}.{k}"),
                        "secrets must never be stored in a project file",
                    ));
                }
                scan_secrets(v, &format!("{path}.{k}"), errors);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(is_semver("1.0.0"));
        assert!(!is_semver("1.0"));
        assert!(!is_semver("v1.0.0"));
        assert!(is_supported_sudp_version("1.2.3"));
        assert!(!is_supported_sudp_version("2.0.0"));
    }

    #[test]
    fn ids_and_paths() {
        assert!(is_reverse_id("org.example.midnight-theme"));
        assert!(!is_reverse_id("Midnight Theme!"));
        assert!(!is_reverse_id("single"));
        assert!(is_safe_relative_path("theme/tokens.json"));
        assert!(!is_safe_relative_path("../escape.json"));
        assert!(!is_safe_relative_path("/etc/passwd"));
        assert!(!is_safe_relative_path("C:\\windows"));
    }

    #[test]
    fn colors() {
        assert!(is_hex_color("#10131C"));
        assert!(is_hex_color("#10131CFF"));
        assert!(!is_hex_color("purple"));
        assert!(!is_hex_color("#12345"));
    }
}
