//! Export sanitization (Milestone I2): "theme from my desktop" must
//! never leak the machine it came from.
//!
//! Sanitization is a pure, deterministic transform over JSON values
//! and plain text. It removes or redacts:
//! - personal home paths (`/home/<user>/…`, `/Users/<user>/…`,
//!   `C:\Users\<user>\…`) — rewritten to `~/…` so the shape of a
//!   path survives without the account name;
//! - secret-bearing keys (API keys, tokens, passwords, credentials,
//!   authorization, cookies, session ids) — dropped entirely;
//! - token-looking string values (common provider prefixes, bearer
//!   headers, JWTs, `token=…` URL parameters) — replaced with
//!   `[redacted]`;
//! - autostart / command-execution keys (`command`, `exec`,
//!   `script`, `autostart`, …) — dropped entirely, appearance only;
//! - machine identifiers (machine/host ids, MAC addresses, serial
//!   numbers) and e-mail addresses in free text.
//!
//! What is deliberately *not* touched: author names and project
//! metadata the user set on purpose, color values, and SHA-256
//! checksums (64 hex chars are content hashes, not secrets).
//! [`NOT_TRACKED_CHECKLIST`] is the user-facing contract shown in
//! the UI and docs; every export reports what it actually removed.

use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RedactionKind {
    PersonalPath,
    Secret,
    Token,
    AutostartCommand,
    MachineId,
    Email,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RedactionAction {
    /// The whole key/value was dropped.
    Removed,
    /// The value was rewritten in place (path shortened, token masked).
    Replaced,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionFinding {
    /// JSON-ish path of the finding, e.g. `manifest.extensions.provider.apiKey`.
    pub path: String,
    pub kind: RedactionKind,
    pub action: RedactionAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecklistItem {
    pub id: &'static str,
    pub label: &'static str,
    pub detail: &'static str,
}

/// The "what is never tracked/exported" checklist (UI + docs).
pub const NOT_TRACKED_CHECKLIST: &[ChecklistItem] = &[
    ChecklistItem {
        id: "personal-paths",
        label: "Personal paths",
        detail: "Home-directory paths are shortened to ~/…; your account name never leaves the machine.",
    },
    ChecklistItem {
        id: "secrets",
        label: "Keys, tokens, passwords",
        detail: "API keys, access tokens, passwords and credentials are removed, never exported.",
    },
    ChecklistItem {
        id: "autostart",
        label: "Autostart & commands",
        detail: "Exported themes are appearance only: command/exec/script/autostart entries are dropped.",
    },
    ChecklistItem {
        id: "machine-ids",
        label: "Machine identifiers",
        detail: "Machine/host ids, MAC addresses and serial numbers are removed.",
    },
    ChecklistItem {
        id: "contact",
        label: "E-mail addresses in free text",
        detail: "E-mail addresses found in descriptions or notes are redacted; the author name you set stays.",
    },
    ChecklistItem {
        id: "history",
        label: "History & timestamps",
        detail: "No capture timestamps, recent-file lists or usage history are recorded in an export.",
    },
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SanitizationReport {
    pub findings: Vec<RedactionFinding>,
    pub checklist: Vec<ChecklistItem>,
}

impl SanitizationReport {
    pub fn new(findings: Vec<RedactionFinding>) -> Self {
        Self {
            findings,
            checklist: NOT_TRACKED_CHECKLIST.to_vec(),
        }
    }
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }
}

/// Normalize a JSON key for comparison: lowercase, drop `_`/`-`/spaces.
fn normalized_key(key: &str) -> String {
    key.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn key_kind(key: &str) -> Option<RedactionKind> {
    match normalized_key(key).as_str() {
        "apikey" | "accesstoken" | "authtoken" | "refreshtoken" | "idtoken" | "password"
        | "passwd" | "secret" | "clientsecret" | "privatekey" | "credential" | "credentials"
        | "authorization" | "cookie" | "sessionid" | "sessiontoken" | "token" | "auth"
        | "bearer" | "sshkey" | "gpgkey" | "session" => Some(RedactionKind::Secret),
        // Note: plain "shell"/"run" are legitimate model keys
        // (rice shell.target) and are not dropped; command-shaped
        // variants below are.
        "command" | "exec" | "script" | "autostart" | "shellcommand" | "startupcommand"
        | "runcommand" | "onstartup" | "logincommand" | "onclick" | "argv" | "spawn" | "hook"
        | "hooks" | "executable" => Some(RedactionKind::AutostartCommand),
        "machineid" | "hostid" | "macaddress" | "serialnumber" | "hardwareid" | "deviceid" => {
            Some(RedactionKind::MachineId)
        }
        _ => None,
    }
}

/// Keys that must never appear in an appearance-only import (I1).
/// Shared with capture validation so import and export agree.
pub fn is_command_key(key: &str) -> bool {
    key_kind(key) == Some(RedactionKind::AutostartCommand)
}

const TOKEN_PREFIXES: &[&str] = &[
    "sk-",
    "sk_live_",
    "sk_test_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "xoxr-",
    "xoxs-",
    "AKIA",
    "AIza",
];

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
}

/// Replace occurrences of `needle` … token-char run with `[redacted]`.
fn redact_prefixed(text: &str, prefixes: &[&str], kinds: &mut Vec<RedactionKind>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    'outer: while !rest.is_empty() {
        for prefix in prefixes {
            if let Some(tail) = rest.strip_prefix(prefix) {
                let run: usize = tail
                    .char_indices()
                    .take_while(|(_, c)| is_token_char(*c))
                    .map(|(i, c)| i + c.len_utf8())
                    .last()
                    .unwrap_or(0);
                // A bare prefix with almost nothing after it is prose,
                // not a token (e.g. the word "sk-" in a note).
                if run >= 8 {
                    out.push_str("[redacted]");
                    kinds.push(RedactionKind::Token);
                    rest = &tail[run..];
                    continue 'outer;
                }
            }
        }
        let mut chars = rest.chars();
        let c = chars.next().expect("rest non-empty");
        out.push(c);
        rest = chars.as_str();
    }
    out
}

/// Redact secret assignments case-insensitively: `Bearer <token>`,
/// `Basic <base64>`, `API_KEY=…`, `token: …`, `password: "…"`, URL
/// userinfo and serial-number assignments (audit V4).
fn redact_assignments(text: &str, kinds: &mut Vec<RedactionKind>) -> String {
    const MARKERS: &[&str] = &[
        "bearer ",
        "basic ",
        "token=",
        "token:",
        "api_key=",
        "api_key:",
        "apikey=",
        "apikey:",
        "api-key=",
        "access_token=",
        "auth_token=",
        "secret=",
        "secret:",
        "password=",
        "password:",
        "authorization:",
        "auth:",
        "serial:",
        "serial=",
        "serial number:",
    ];
    let mut out = text.to_string();
    for marker in MARKERS {
        let mut rebuilt = String::with_capacity(out.len());
        let mut rest = out.as_str();
        loop {
            let lower = rest.to_ascii_lowercase();
            let Some(pos) = lower.find(marker) else { break };
            let value_start = pos + marker.len();
            let tail = &rest[value_start..];
            // Skip spaces and an opening quote before the value.
            let skip = tail
                .char_indices()
                .take_while(|(_, c)| *c == ' ' || *c == '"' || *c == '\'')
                .map(|(i, c)| i + c.len_utf8())
                .last()
                .unwrap_or(0);
            let value = &tail[skip..];
            let run: usize = value
                .char_indices()
                .take_while(|(_, c)| is_token_char(*c) || *c == '+' || *c == '/' || *c == '=')
                .map(|(i, c)| i + c.len_utf8())
                .last()
                .unwrap_or(0);
            if run >= 4 {
                rebuilt.push_str(&rest[..value_start + skip]);
                rebuilt.push_str("[redacted]");
                kinds.push(RedactionKind::Token);
                rest = &value[run..];
            } else {
                rebuilt.push_str(&rest[..value_start]);
                rest = tail;
            }
        }
        rebuilt.push_str(rest);
        out = rebuilt;
    }
    out
}

/// `https://user:pass@host` -> `https://[redacted]@host`.
fn redact_url_userinfo(text: &str, kinds: &mut Vec<RedactionKind>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("://") {
        let after = &rest[pos + 3..];
        let authority_end = after
            .find(|c: char| c == '/' || c.is_whitespace() || c == '"' || c == '\'')
            .unwrap_or(after.len());
        let authority = &after[..authority_end];
        if let Some(at) = authority.rfind('@') {
            if at > 0 {
                out.push_str(&rest[..pos + 3]);
                out.push_str("[redacted]@");
                kinds.push(RedactionKind::Token);
                rest = &authority[at + 1..];
                // rest now starts at host; continue scanning after it
                // by re-attaching the remainder beyond the authority.
                let remainder = &after[authority_end..];
                out.push_str(rest);
                rest = remainder;
                continue;
            }
        }
        out.push_str(&rest[..pos + 3]);
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Whole PEM blocks (`-----BEGIN … PRIVATE KEY-----` … `-----END …-----`).
fn redact_pem_blocks(text: &str, kinds: &mut Vec<RedactionKind>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("-----BEGIN") {
        let after = &rest[start..];
        if let Some(end_rel) = after.find("-----END") {
            if let Some(close_rel) = after[end_rel..].find("-----") {
                let block_end = end_rel + close_rel + 5;
                out.push_str(&rest[..start]);
                out.push_str("[redacted]");
                kinds.push(RedactionKind::Secret);
                rest = &after[block_end..];
                continue;
            }
        }
        break;
    }
    out.push_str(rest);
    out
}

/// MAC addresses (`aa:bb:cc:dd:ee:ff`) in free text.
fn redact_mac_addresses(text: &str, kinds: &mut Vec<RedactionKind>) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        let is_mac = i + 17 <= bytes.len()
            && (0..6).all(|g| {
                let s = i + g * 3;
                bytes[s].is_ascii_hexdigit()
                    && bytes[s + 1].is_ascii_hexdigit()
                    && (g == 5 || bytes[s + 2] == b':')
            })
            && (i == 0 || !bytes[i - 1].is_ascii_hexdigit())
            && (i + 17 == bytes.len() || !bytes[i + 17].is_ascii_hexdigit());
        if is_mac {
            out.push_str("[redacted]");
            kinds.push(RedactionKind::MachineId);
            i += 17;
        } else {
            let ch_len = text[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
            out.push_str(&text[i..i + ch_len]);
            i += ch_len;
        }
    }
    out
}

/// `/home/<user>/rest` → `~/rest`; also `/Users/…`, `C:\Users\…`.
fn redact_home_paths(text: &str, kinds: &mut Vec<RedactionKind>) -> String {
    let mut out = text.to_string();
    for (marker, sep) in [
        ("/var/home/", '/'),
        ("/home/", '/'),
        ("/Users/", '/'),
        ("C:/Users/", '/'),
        ("c:/Users/", '/'),
        ("\\Users\\", '\\'),
    ] {
        let mut rebuilt = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(pos) = rest.find(marker) {
            let after = &rest[pos + marker.len()..];
            let user_len = after
                .char_indices()
                .take_while(|(_, c)| *c != sep && !c.is_whitespace() && *c != '"' && *c != '\'')
                .map(|(i, c)| i + c.len_utf8())
                .last()
                .unwrap_or(0);
            if user_len == 0 {
                // Not a home path (e.g. "/home/ /home/morena/x"):
                // skip this occurrence, keep scanning (audit V4).
                rebuilt.push_str(&rest[..pos + marker.len()]);
                rest = after;
                continue;
            }
            rebuilt.push_str(&rest[..pos]);
            rebuilt.push('~');
            kinds.push(RedactionKind::PersonalPath);
            rest = &after[user_len..];
        }
        rebuilt.push_str(rest);
        out = rebuilt;
    }
    out
}

/// JWTs (`eyJ….….…`) — three base64url segments, first starting `eyJ`.
fn redact_jwts(text: &str, kinds: &mut Vec<RedactionKind>) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_inclusive(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
        let core = word.trim_end_matches(|c: char| c.is_whitespace() || c == '"' || c == '\'');
        let suffix = &word[core.len()..];
        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() == 3
            && parts[0].starts_with("eyJ")
            && parts
                .iter()
                .all(|p| p.len() >= 8 && p.chars().all(is_token_char))
        {
            out.push_str("[redacted]");
            kinds.push(RedactionKind::Token);
        } else {
            out.push_str(core);
        }
        out.push_str(suffix);
    }
    out
}

/// E-mail addresses in free text → `[redacted]`.
fn redact_emails(text: &str, kinds: &mut Vec<RedactionKind>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('@') {
        // Walk back over the local part, forward over the domain.
        let local_start = rest[..at]
            .char_indices()
            .rev()
            .take_while(|(_, c)| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
            .map(|(i, _)| i)
            .last()
            .unwrap_or(at);
        let domain = &rest[at + 1..];
        let domain_len = domain
            .char_indices()
            .take_while(|(_, c)| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
            .map(|(i, c)| i + c.len_utf8())
            .last()
            .unwrap_or(0);
        let domain_str = &domain[..domain_len];
        let looks_like_email = local_start < at
            && domain_str.contains('.')
            && !domain_str.starts_with('.')
            && !domain_str.ends_with('.');
        if looks_like_email {
            out.push_str(&rest[..local_start]);
            out.push_str("[redacted]");
            kinds.push(RedactionKind::Email);
            rest = &domain[domain_len..];
        } else {
            out.push_str(&rest[..at + 1]);
            rest = &rest[at + 1..];
        }
    }
    out.push_str(rest);
    out
}

/// Sanitize one string; returns the cleaned text and what was hit.
pub fn sanitize_string(text: &str) -> (String, Vec<RedactionKind>) {
    let mut kinds = Vec::new();
    let step = redact_pem_blocks(text, &mut kinds);
    let step = redact_home_paths(&step, &mut kinds);
    let step = redact_url_userinfo(&step, &mut kinds);
    let step = redact_assignments(&step, &mut kinds);
    let step = redact_mac_addresses(&step, &mut kinds);
    let step = redact_prefixed(&step, TOKEN_PREFIXES, &mut kinds);
    let step = redact_jwts(&step, &mut kinds);
    let step = redact_emails(&step, &mut kinds);
    (step, kinds)
}

/// Sanitize a JSON value recursively. `path` prefixes finding paths.
pub fn sanitize_value(value: &Value, path: &str) -> (Value, Vec<RedactionFinding>) {
    let mut findings = Vec::new();
    let cleaned = sanitize_inner(value, path, &mut findings);
    (cleaned, findings)
}

fn sanitize_inner(value: &Value, path: &str, findings: &mut Vec<RedactionFinding>) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, child) in map {
                let child_path = format!("{path}.{key}");
                if let Some(kind) = key_kind(key) {
                    findings.push(RedactionFinding {
                        path: child_path,
                        kind,
                        action: RedactionAction::Removed,
                    });
                    continue;
                }
                out.insert(key.clone(), sanitize_inner(child, &child_path, findings));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .enumerate()
                .map(|(i, item)| sanitize_inner(item, &format!("{path}[{i}]"), findings))
                .collect(),
        ),
        Value::String(text) => {
            let (cleaned, kinds) = sanitize_string(text);
            for kind in kinds {
                findings.push(RedactionFinding {
                    path: path.to_string(),
                    kind,
                    action: RedactionAction::Replaced,
                });
            }
            Value::String(cleaned)
        }
        other => other.clone(),
    }
}

/// Sanitize plain text (README, notes) line content as a whole.
pub fn sanitize_text(text: &str, path: &str) -> (String, Vec<RedactionFinding>) {
    let (cleaned, kinds) = sanitize_string(text);
    let findings = kinds
        .into_iter()
        .map(|kind| RedactionFinding {
            path: path.to_string(),
            kind,
            action: RedactionAction::Replaced,
        })
        .collect();
    (cleaned, findings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn home_paths_shortened_account_name_gone() {
        let (clean, kinds) = sanitize_string("wallpaper at /home/morena/Pictures/sky.png end");
        assert_eq!(clean, "wallpaper at ~/Pictures/sky.png end");
        assert_eq!(kinds, vec![RedactionKind::PersonalPath]);
        let (clean, _) = sanitize_string("/Users/anna/theme.json and C:\\Users\\bob\\x.toml");
        assert!(!clean.contains("anna") && !clean.contains("bob"), "{clean}");
    }

    #[test]
    fn secret_and_command_keys_dropped_recursively() {
        let value = json!({
            "name": "Mine",
            "extensions": {
                "provider": {"apiKey": "sk-1234567890abcdef", "model": "x"},
                "autostart": "noctalia &",
                "nested": [{"command": "rm -rf /"}, {"exec": "evil"}, {"script": "x.sh"}]
            },
            "machineId": "abc-123"
        });
        let (clean, findings) = sanitize_value(&value, "manifest");
        let text = clean.to_string();
        assert!(!text.contains("sk-"), "{text}");
        assert!(!text.contains("rm -rf"), "{text}");
        assert!(!text.contains("abc-123"), "{text}");
        assert!(text.contains("Mine") && text.contains("\"model\":\"x\""));
        assert_eq!(findings.len(), 6);
        assert!(findings
            .iter()
            .any(|f| f.kind == RedactionKind::AutostartCommand));
    }

    #[test]
    fn token_shapes_redacted_in_free_text() {
        let (clean, kinds) = sanitize_string(
            "key ghp_1234567890abcdefghij and Bearer abcdef123456 and https://x.test/?token=abcdef123456",
        );
        assert!(!clean.contains("ghp_"), "{clean}");
        assert!(!clean.contains("abcdef123456"), "{clean}");
        assert_eq!(kinds.len(), 3);
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.signaturepart1";
        let (clean, _) = sanitize_string(&format!("auth {jwt} done"));
        assert!(!clean.contains("eyJ"), "{clean}");
    }

    #[test]
    fn checksums_colors_and_author_survive() {
        // A 64-char hex SHA-256 is a content hash, not a secret.
        let sha = "a".repeat(64);
        let value = json!({
            "author": "Example Author",
            "sha256": sha,
            "colors": {"primary": "#9B87FF"},
            "note": "contact me at home"
        });
        let (clean, findings) = sanitize_value(&value, "package");
        assert_eq!(clean, value);
        assert!(findings.is_empty());
    }

    #[test]
    fn emails_redacted_but_handles_kept() {
        let (clean, kinds) = sanitize_string("write to morena@example.com or @scarlix");
        assert_eq!(clean, "write to [redacted] or @scarlix");
        assert_eq!(kinds, vec![RedactionKind::Email]);
    }

    #[test]
    fn audit_v4_shapes_redacted() {
        for (input, gone) in [
            ("API_KEY=supersecretvalue", "supersecretvalue"),
            ("token: abcdef123456", "abcdef123456"),
            ("https://user:hunter2pass@example.com/x", "hunter2pass"),
            ("mac aa:bb:cc:dd:ee:ff here", "aa:bb"),
            ("/home/ /home/morena/secret.txt", "morena"),
            ("/var/home/morena/x and C:/Users/morena/y", "morena"),
            ("Authorization: Bearer abcdef123456", "abcdef123456"),
        ] {
            let (clean, _) = sanitize_string(input);
            assert!(!clean.contains(gone), "{input} -> {clean}");
        }
        let pem = "-----BEGIN PRIVATE KEY-----\nMIIBsecret\n-----END PRIVATE KEY-----";
        let (clean, _) = sanitize_string(pem);
        assert!(!clean.contains("MIIBsecret"), "{clean}");
        let value =
            json!({"token": "x", "auth": "y", "onClick": "evil", "shell": {"target": "noctalia"}});
        let (clean, _) = sanitize_value(&value, "doc");
        let text = clean.to_string();
        assert!(
            !text.contains("evil") && text.contains("noctalia"),
            "{text}"
        );
    }

    #[test]
    fn checklist_covers_the_contract() {
        let ids: Vec<&str> = NOT_TRACKED_CHECKLIST.iter().map(|i| i.id).collect();
        for expected in ["personal-paths", "secrets", "autostart", "machine-ids"] {
            assert!(ids.contains(&expected), "{ids:?}");
        }
        assert!(is_command_key("command") && is_command_key("Exec"));
        assert!(!is_command_key("description"));
    }
}
