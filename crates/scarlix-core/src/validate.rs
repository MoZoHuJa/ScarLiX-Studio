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
    if v.len() > 64 {
        return false;
    }
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.len() <= 10
                && p.chars().all(|c| c.is_ascii_digit())
                // Strict semver: no leading zeros ("01.02.003" is invalid).
                && (p.len() == 1 || !p.starts_with('0'))
        })
}

/// SUDP format version: semver with major == 1. Unsupported majors are
/// rejected; compatible minors are accepted (guide section 6.5).
pub fn is_supported_sudp_version(v: &str) -> bool {
    is_semver(v) && v.starts_with("1.")
}

/// Reverse-domain identifier, e.g. `org.example.midnight-theme`.
pub fn is_reverse_id(id: &str) -> bool {
    if id.len() > 253 {
        return false;
    }
    let labels: Vec<&str> = id.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && l.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                && !l.starts_with('-')
                && !l.ends_with('-')
        })
}

/// Canonical project-relative path: no absolute paths, no Windows
/// drive, no backslashes, no `..`/`.`/empty segments (so `a//b`,
/// `a/./b`, `./a`, `.` and trailing slashes are all refused), no
/// control characters. One definition shared by validation and
/// storage resolution (audit V7/N2).
pub fn is_safe_relative_path(p: &str) -> bool {
    if p.is_empty() || p.len() > 4096 || p.starts_with('/') || p.contains('\\') {
        return false;
    }
    if p.chars().any(|c| c.is_control()) {
        return false;
    }
    let bytes = p.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return false;
    }
    p.split('/')
        .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// Studio bookkeeping paths inside a destination directory. Payloads
/// (export plans, packages, presets, dotfiles) must never write these:
/// doing so would overwrite the managed manifest or transaction
/// backups (audit V1/V7/S3).
pub fn is_reserved_bookkeeping_path(p: &str) -> bool {
    p == ".scarlix-managed.json" || p == ".scarlix-backups" || p.starts_with(".scarlix-backups/")
}

/// Bounded display text: non-empty after trim, at most `max_len`
/// chars, no control characters (newlines included). Shared by
/// theme/rice/widget/plugin validators so rendered configs cannot
/// be injected through a label or font family (audit V12).
pub fn is_safe_text(value: &str, max_len: usize) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= max_len
        && !value.chars().any(|c| c.is_control())
}

/// Font family name: safe text without CSS/config metacharacters.
pub fn is_safe_font_family(value: &str) -> bool {
    is_safe_text(value, 128)
        && !value.contains([';', '{', '}', '(', ')', '<', '>', '"', '\'', '\\', '/', '='])
}

/// `#RRGGBB` or `#RRGGBBAA` sRGB hex color.
pub fn is_hex_color(c: &str) -> bool {
    let Some(hex) = c.strip_prefix('#') else {
        return false;
    };
    (hex.len() == 6 || hex.len() == 8) && hex.chars().all(|ch| ch.is_ascii_hexdigit())
}

/// Normalized secret-ish key names (lowercase, `-`/`_`/`.` removed).
/// Shared vocabulary with `sanitize.rs` (audit V4).
pub(crate) const SECRET_KEYS: &[&str] = &[
    "apikey",
    "accesstoken",
    "authtoken",
    "refreshtoken",
    "idtoken",
    "token",
    "auth",
    "authorization",
    "bearer",
    "password",
    "passwd",
    "secret",
    "clientsecret",
    "privatekey",
    "sshkey",
    "gpgkey",
    "cookie",
    "session",
    "sessionid",
    "credentials",
    "credential",
];

pub(crate) fn normalize_key(k: &str) -> String {
    k.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

pub(crate) fn is_secret_key(k: &str) -> bool {
    SECRET_KEYS.contains(&normalize_key(k).as_str())
}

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
                if is_secret_key(k) {
                    errors.push(ValidationError::new(
                        format!("{path}.{k}"),
                        "secrets must never be stored in a project file",
                    ));
                }
                scan_secrets(v, &format!("{path}.{k}"), errors);
            }
        }
        serde_json::Value::String(s) => {
            let lower = s.to_ascii_lowercase();
            if lower.contains("bearer ")
                || s.contains("-----BEGIN")
                || lower.contains("private key-----")
            {
                errors.push(ValidationError::new(
                    path.to_string(),
                    "secrets must never be stored in a project file",
                ));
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
    fn strict_semver_and_canonical_paths() {
        assert!(!is_semver("01.02.003"));
        assert!(!is_semver("1.0.0.0"));
        assert!(is_semver("0.0.0"));
        for bad in [".", "./a", "a//b", "a/./b", "a/", "a/../b", ""] {
            assert!(!is_safe_relative_path(bad), "{bad:?}");
        }
        assert!(is_safe_relative_path("a/b-c_d.txt"));
        assert!(is_reserved_bookkeeping_path(".scarlix-managed.json"));
        assert!(is_reserved_bookkeeping_path(".scarlix-backups/tx-0001/x"));
        assert!(!is_reserved_bookkeeping_path("theme/tokens.json"));
        assert!(!is_reverse_id(&format!("org.{}", "a".repeat(300))));
    }

    #[test]
    fn secret_scan_covers_plain_token_and_bearer_values() {
        for json in [
            r#"{"token":"x"}"#,
            r#"{"auth":"x"}"#,
            r#"{"client_secret":"x"}"#,
            r#"{"note":"Authorization: Bearer abcdef"}"#,
        ] {
            let v: serde_json::Value = serde_json::from_str(json).unwrap();
            let mut errors = Vec::new();
            scan_secrets(&v, "$", &mut errors);
            assert!(!errors.is_empty(), "{json}");
        }
    }

    #[test]
    fn colors() {
        assert!(is_hex_color("#10131C"));
        assert!(is_hex_color("#10131CFF"));
        assert!(!is_hex_color("purple"));
        assert!(!is_hex_color("#12345"));
    }
}
