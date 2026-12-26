//! Registry / marketplace for presets and plugins (point 9).
//!
//! A registry is a static index (`index.json`, format
//! `scarlix.registry` 1.0.0) plus artifact files it points at.
//! There is no hosted ScarLiX registry service: a source is either
//! a local directory / index file (offline, e.g. a fixture or a
//! synced folder) or an HTTPS URL the user explicitly adds and
//! explicitly refreshes. Plain HTTP is accepted only for loopback
//! hosts (local test servers) and is named as such; nothing is
//! fetched automatically, ever, and redirects are never followed.
//!
//! Trust model, same honesty rules as Milestone K:
//! - every entry pins the artifact SHA-256 and size; the download
//!   is verified against both before anything is inspected or
//!   installed, and a mismatch is a hard refusal;
//! - the index and each entry may carry an HMAC-SHA256 signature
//!   (the existing K3 signing model — a shared key from a named
//!   environment variable). A *failed* verification blocks the
//!   install; `unsigned` / `no-key` / `unsupported-algorithm`
//!   (e.g. Ed25519, for which no dependency is bundled) are
//!   reported as unverified, never claimed checked. A source may
//!   set `requireSignature`, in which case only a verified index
//!   *and* entry signature may install;
//! - channels are `stable` / `beta` / `rolling`; a source follows
//!   one channel and entries from other channels are listed but
//!   not installable from that source. Updating is always an
//!   explicit install of a named version, never automatic;
//! - declared trust (`native` / `sandboxed` / `try-then-promote`)
//!   is re-checked against the actual artifact payload: a
//!   `sandboxed` claim for code is refused, and installing code
//!   natively needs the same explicit acknowledgement as K3;
//! - installation itself is the existing transactional package
//!   plan/apply (`package::plan_install` / `apply_install`) into
//!   `<install-root>/<id>/<version>`. Studio never enables a
//!   plugin in its shell and never executes artifact code.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::package::{
    apply_install, inspect_package, plan_install, InstallPlan, InstallReport, SignatureMetadata,
};
use crate::package_trust::{
    assess_trust, hmac_sha256_hex, signing_key_from_env, validate_trust_level, SignatureStatus,
    TrustAssessment, DEFAULT_SIGNING_KEY_ENV, HMAC_ALGORITHM,
};
use crate::storage::{atomic_write_bytes, resolve_inside, ProjectError};
use crate::transaction::sha256_hex;
use crate::validate::{is_reverse_id, is_safe_relative_path, is_semver, ValidationError};

pub const REGISTRY_FORMAT: &str = "scarlix.registry";
pub const REGISTRY_VERSION: &str = "1.0.0";
pub const REGISTRY_INDEX_FILE: &str = "index.json";
pub const REGISTRY_SOURCES_FORMAT: &str = "scarlix.registry-sources";

const MAX_INDEX_BYTES: usize = 4 * 1024 * 1024;
const MAX_ARTIFACT_BYTES: usize = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 4096;
pub const REGISTRY_KINDS: &[&str] = &["preset", "plugin", "theme", "widget"];
pub const REGISTRY_CHANNELS: &[&str] = &["stable", "beta", "rolling"];

fn err(code: &'static str, message: impl Into<String>) -> ProjectError {
    ProjectError::new(code, message)
}

// ---------------------------------------------------------------------------
// Index format
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryArtifact {
    /// Relative path inside the registry (resolved against the
    /// index location) or an absolute HTTPS URL. Plain HTTP is
    /// accepted only for loopback hosts.
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryEntry {
    pub id: String,
    /// `preset`, `plugin`, `theme` or `widget`.
    pub kind: String,
    pub name: String,
    pub version: String,
    /// `stable`, `beta` or `rolling`.
    pub channel: String,
    pub license: String,
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Declared trust level; re-checked against the artifact.
    pub trust: String,
    pub artifact: RegistryArtifact,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<SignatureMetadata>,
    /// Unknown fields are preserved (and covered by the entry
    /// signature) instead of being silently dropped.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryIndex {
    pub format: String,
    pub version: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub entries: Vec<RegistryEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<SignatureMetadata>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

fn is_hex_sha256(value: &str) -> bool {
    value.len() == 64 && value.chars().all(|c| c.is_ascii_hexdigit())
}

/// `https://…` anywhere, `http://…` only for loopback hosts, no
/// embedded credentials, no whitespace/control characters.
pub fn is_allowed_remote_url(url: &str) -> bool {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let (scheme, rest) = match url.split_once("://") {
        Some(parts) => parts,
        None => return false,
    };
    if rest.is_empty() || rest.contains('@') {
        return false;
    }
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    if host.is_empty() {
        return false;
    }
    match scheme {
        "https" => true,
        "http" => matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "::1"),
        _ => false,
    }
}

fn is_loopback_http(url: &str) -> bool {
    url.starts_with("http://") && is_allowed_remote_url(url)
}

impl RegistryEntry {
    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        let mut push = |path: &str, message: String| {
            errors.push(ValidationError::new(path, message));
        };
        if !is_reverse_id(&self.id) {
            push("id", format!("invalid reverse-domain id {:?}", self.id));
        }
        if !REGISTRY_KINDS.contains(&self.kind.as_str()) {
            push(
                "kind",
                format!(
                    "must be one of {}, got {:?}",
                    REGISTRY_KINDS.join(", "),
                    self.kind
                ),
            );
        }
        if self.name.trim().is_empty() {
            push("name", "required".into());
        }
        if !is_semver(&self.version) {
            push("version", format!("invalid semver {:?}", self.version));
        }
        if !REGISTRY_CHANNELS.contains(&self.channel.as_str()) {
            push(
                "channel",
                format!(
                    "must be one of {}, got {:?}",
                    REGISTRY_CHANNELS.join(", "),
                    self.channel
                ),
            );
        }
        if self.license.trim().is_empty() {
            push(
                "license",
                "required (a missing license is not a license grant)".into(),
            );
        }
        if self.author.trim().is_empty() {
            push("author", "required".into());
        }
        if !matches!(
            self.trust.as_str(),
            "native" | "sandboxed" | "try-then-promote"
        ) {
            push(
                "trust",
                format!(
                    "must be native, sandboxed or try-then-promote, got {:?}",
                    self.trust
                ),
            );
        }
        let url = self.artifact.url.trim();
        if url.is_empty() {
            push("artifact.url", "required".into());
        } else if url.contains("://") {
            if !is_allowed_remote_url(url) {
                push(
                    "artifact.url",
                    "must be an HTTPS URL without embedded credentials (plain HTTP only for loopback test servers)".into(),
                );
            }
        } else if !is_safe_relative_path(url) {
            push(
                "artifact.url",
                format!("must be a safe relative path, got {url:?}"),
            );
        }
        if !is_hex_sha256(&self.artifact.sha256) {
            push(
                "artifact.sha256",
                "must be a 64-character hex SHA-256".into(),
            );
        }
        if self.artifact.size == 0 || self.artifact.size > MAX_ARTIFACT_BYTES as u64 {
            push(
                "artifact.size",
                format!("must be between 1 and {MAX_ARTIFACT_BYTES} bytes"),
            );
        }
        if let Some(signature) = &self.signature {
            if signature.algorithm.trim().is_empty()
                || signature.signer.trim().is_empty()
                || signature.value.trim().is_empty()
            {
                push(
                    "signature",
                    "algorithm, signer and value must all be non-empty".into(),
                );
            }
        }
        errors
    }
}

impl RegistryIndex {
    pub fn from_json(text: &str) -> Result<Self, ProjectError> {
        let index: Self = serde_json::from_str(text).map_err(|e| {
            err(
                "REGISTRY_INDEX_INVALID",
                format!("registry index is not valid JSON ({e})"),
            )
        })?;
        let issues = index.validate();
        if !issues.is_empty() {
            return Err(ProjectError {
                code: "REGISTRY_INDEX_INVALID",
                message: format!(
                    "registry index failed validation ({} issue(s))",
                    issues.len()
                ),
                issues,
            });
        }
        Ok(index)
    }

    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if self.format != REGISTRY_FORMAT {
            errors.push(ValidationError::new(
                "format",
                format!("must be {REGISTRY_FORMAT:?}"),
            ));
        }
        if self.version != REGISTRY_VERSION {
            errors.push(ValidationError::new(
                "version",
                format!(
                    "unsupported registry index version {:?} (expected {REGISTRY_VERSION})",
                    self.version
                ),
            ));
        }
        if self.name.trim().is_empty() {
            errors.push(ValidationError::new("name", "required"));
        }
        if self.entries.len() > MAX_ENTRIES {
            errors.push(ValidationError::new(
                "entries",
                format!("at most {MAX_ENTRIES} entries"),
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for (i, entry) in self.entries.iter().enumerate() {
            for issue in entry.validate() {
                errors.push(ValidationError::new(
                    format!("entries[{i}].{}", issue.path),
                    issue.message,
                ));
            }
            let key = format!("{}@{}#{}", entry.id, entry.version, entry.channel);
            if !seen.insert(key) {
                errors.push(ValidationError::new(
                    format!("entries[{i}]"),
                    format!(
                        "duplicate entry {} {} on channel {}",
                        entry.id, entry.version, entry.channel
                    ),
                ));
            }
        }
        if let Some(signature) = &self.signature {
            if signature.algorithm.trim().is_empty()
                || signature.signer.trim().is_empty()
                || signature.value.trim().is_empty()
            {
                errors.push(ValidationError::new(
                    "signature",
                    "algorithm, signer and value must all be non-empty",
                ));
            }
        }
        errors
    }

    pub fn find_entry(&self, id: &str, version: &str) -> Option<&RegistryEntry> {
        self.entries
            .iter()
            .find(|e| e.id == id && e.version == version)
    }
}

// ---------------------------------------------------------------------------
// Signing (existing K3 HMAC-SHA256 model)
// ---------------------------------------------------------------------------

fn canonical_bytes<T: Serialize>(value: &T) -> Result<Vec<u8>, ProjectError> {
    let mut json = serde_json::to_value(value)
        .map_err(|e| err("REGISTRY_INVALID", format!("canonicalize: {e}")))?;
    if let Some(signature) = json
        .as_object_mut()
        .and_then(|object| object.get_mut("signature"))
        .and_then(|s| s.as_object_mut())
    {
        signature.insert("value".into(), serde_json::Value::String(String::new()));
    }
    serde_json::to_vec(&json).map_err(|e| err("REGISTRY_INVALID", format!("canonicalize: {e}")))
}

fn check_signer_key(signer: &str, key: &[u8]) -> Result<(), ProjectError> {
    if signer.trim().is_empty() {
        return Err(err(
            "REGISTRY_SIGN_INVALID",
            "signer label must not be empty",
        ));
    }
    if key.len() < 16 {
        return Err(err(
            "REGISTRY_SIGN_INVALID",
            "signing key is too short (at least 16 bytes); use a long random secret in the environment variable",
        ));
    }
    Ok(())
}

pub fn sign_registry_entry(
    entry: &mut RegistryEntry,
    signer: &str,
    key: &[u8],
) -> Result<(), ProjectError> {
    check_signer_key(signer, key)?;
    entry.signature = Some(SignatureMetadata {
        algorithm: HMAC_ALGORITHM.into(),
        signer: signer.trim().to_string(),
        value: String::new(),
    });
    let value = hmac_sha256_hex(key, &canonical_bytes(entry)?);
    if let Some(signature) = &mut entry.signature {
        signature.value = value;
    }
    Ok(())
}

pub fn sign_registry_index(
    index: &mut RegistryIndex,
    signer: &str,
    key: &[u8],
) -> Result<(), ProjectError> {
    check_signer_key(signer, key)?;
    index.signature = Some(SignatureMetadata {
        algorithm: HMAC_ALGORITHM.into(),
        signer: signer.trim().to_string(),
        value: String::new(),
    });
    let value = hmac_sha256_hex(key, &canonical_bytes(index)?);
    if let Some(signature) = &mut index.signature {
        signature.value = value;
    }
    Ok(())
}

fn mac_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.bytes().zip(b.bytes()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn verify_signature<T: Serialize>(
    value: &T,
    signature: Option<&SignatureMetadata>,
    key: Option<&[u8]>,
    what: &str,
) -> SignatureStatus {
    let Some(signature) = signature else {
        return SignatureStatus {
            status: "unsigned".into(),
            algorithm: None,
            signer: None,
            detail: format!(
                "{what} carries no signature; artifact hashes prove the download matches the index, not who produced it"
            ),
        };
    };
    if signature.algorithm != HMAC_ALGORITHM {
        return SignatureStatus {
            status: "unsupported-algorithm".into(),
            algorithm: Some(signature.algorithm.clone()),
            signer: Some(signature.signer.clone()),
            detail: format!(
                "signature algorithm {:?} is not verified by this version (only {HMAC_ALGORITHM} is implemented; no Ed25519 dependency is bundled) — treat the publisher as unverified",
                signature.algorithm
            ),
        };
    }
    let Some(key) = key else {
        return SignatureStatus {
            status: "no-key".into(),
            algorithm: Some(signature.algorithm.clone()),
            signer: Some(signature.signer.clone()),
            detail: format!(
                "{what} is HMAC-signed but no verification key was supplied (set the key environment variable); not verified"
            ),
        };
    };
    let canonical = match canonical_bytes(value) {
        Ok(bytes) => bytes,
        Err(e) => {
            return SignatureStatus {
                status: "failed".into(),
                algorithm: Some(signature.algorithm.clone()),
                signer: Some(signature.signer.clone()),
                detail: format!("{what} cannot be canonicalized: {}", e.message),
            }
        }
    };
    if mac_eq(
        &hmac_sha256_hex(key, &canonical),
        &signature.value.to_ascii_lowercase(),
    ) {
        SignatureStatus {
            status: "verified".into(),
            algorithm: Some(signature.algorithm.clone()),
            signer: Some(signature.signer.clone()),
            detail: format!(
                "HMAC-SHA256 verified: the {what} is unchanged and was produced by a holder of the shared key. This is not a public publisher identity — anyone with the key can sign."
            ),
        }
    } else {
        SignatureStatus {
            status: "failed".into(),
            algorithm: Some(signature.algorithm.clone()),
            signer: Some(signature.signer.clone()),
            detail: format!(
                "HMAC-SHA256 verification FAILED for the {what}: it changed after signing or the key is wrong. Do not install."
            ),
        }
    }
}

pub fn verify_registry_index_signature(
    index: &RegistryIndex,
    key: Option<&[u8]>,
) -> SignatureStatus {
    verify_signature(index, index.signature.as_ref(), key, "registry index")
}

pub fn verify_registry_entry_signature(
    entry: &RegistryEntry,
    key: Option<&[u8]>,
) -> SignatureStatus {
    verify_signature(entry, entry.signature.as_ref(), key, "registry entry")
}

/// Build an index entry from a local package archive: id, name,
/// version, license and author come from the package manifest,
/// the artifact hash/size from the archive bytes. The archive is
/// fully inspected (checksums verified, nothing extracted).
pub fn registry_entry_for_package(
    archive_path: &Path,
    kind: &str,
    channel: &str,
    trust: &str,
    artifact_url: &str,
) -> Result<RegistryEntry, ProjectError> {
    let inspect = inspect_package(archive_path)?;
    let entry = RegistryEntry {
        id: inspect.manifest.id.clone(),
        kind: kind.into(),
        name: inspect.manifest.name.clone(),
        version: inspect.manifest.version.clone(),
        channel: channel.into(),
        license: inspect.manifest.license.clone(),
        author: inspect.manifest.author.clone(),
        description: inspect.manifest.description.clone(),
        tags: Vec::new(),
        trust: trust.into(),
        artifact: RegistryArtifact {
            url: artifact_url.into(),
            sha256: inspect.archive_sha256.clone(),
            size: inspect.archive_size,
        },
        signature: None,
        extra: BTreeMap::new(),
    };
    let issues = entry.validate();
    if !issues.is_empty() {
        return Err(ProjectError {
            code: "REGISTRY_ENTRY_INVALID",
            message: "registry entry failed validation".into(),
            issues,
        });
    }
    Ok(entry)
}

// ---------------------------------------------------------------------------
// Sources (user-added registry definitions, persisted as JSON)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrySource {
    pub id: String,
    pub name: String,
    /// Local directory, local index file, or HTTPS index URL
    /// (plain HTTP only for loopback test servers).
    pub location: String,
    /// Channel this source follows: `stable`, `beta` or `rolling`.
    pub channel: String,
    /// When true, only entries with a verified index *and* entry
    /// HMAC signature may install from this source.
    #[serde(default)]
    pub require_signature: bool,
    /// Environment variable holding the shared HMAC key. Only the
    /// name is stored, never the key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_key_env: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl RegistrySource {
    pub fn is_remote(&self) -> bool {
        self.location.contains("://")
    }

    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if !is_reverse_id(&self.id) {
            errors.push(ValidationError::new(
                "id",
                format!("invalid reverse-domain id {:?}", self.id),
            ));
        }
        if self.name.trim().is_empty() {
            errors.push(ValidationError::new("name", "required"));
        }
        if self.location.trim().is_empty() {
            errors.push(ValidationError::new("location", "required"));
        } else if self.is_remote() && !is_allowed_remote_url(self.location.trim()) {
            errors.push(ValidationError::new(
                "location",
                "must be an HTTPS URL without embedded credentials (plain HTTP only for loopback test servers), or a local path",
            ));
        }
        if !REGISTRY_CHANNELS.contains(&self.channel.as_str()) {
            errors.push(ValidationError::new(
                "channel",
                format!(
                    "must be one of {}, got {:?}",
                    REGISTRY_CHANNELS.join(", "),
                    self.channel
                ),
            ));
        }
        if let Some(env) = &self.signing_key_env {
            if signing_key_from_env(env).is_err() && !crate::ai::is_secret_env_name(env.trim()) {
                errors.push(ValidationError::new(
                    "signingKeyEnv",
                    "must be an uppercase name containing a KEY, TOKEN or SECRET segment",
                ));
            }
        }
        errors
    }

    fn verification_key(&self) -> Option<Vec<u8>> {
        let env = self
            .signing_key_env
            .as_deref()
            .unwrap_or(DEFAULT_SIGNING_KEY_ENV);
        signing_key_from_env(env).ok()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegistrySourcesFile {
    format: String,
    sources: Vec<RegistrySource>,
}

pub fn load_registry_sources(path: &Path) -> Result<Vec<RegistrySource>, ProjectError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let bytes =
        fs::read(path).map_err(|e| err("IO_ERROR", format!("reading {}: {e}", path.display())))?;
    if bytes.len() > MAX_INDEX_BYTES {
        return Err(err(
            "REGISTRY_SOURCES_INVALID",
            "registry sources file is too large",
        ));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| err("REGISTRY_SOURCES_INVALID", "sources file is not UTF-8"))?;
    let file: RegistrySourcesFile = serde_json::from_str(&text).map_err(|e| {
        err(
            "REGISTRY_SOURCES_INVALID",
            format!("sources file is not valid JSON ({e})"),
        )
    })?;
    if file.format != REGISTRY_SOURCES_FORMAT {
        return Err(err(
            "REGISTRY_SOURCES_INVALID",
            format!("expected format {REGISTRY_SOURCES_FORMAT:?}"),
        ));
    }
    for source in &file.sources {
        let issues = source.validate();
        if !issues.is_empty() {
            return Err(ProjectError {
                code: "REGISTRY_SOURCES_INVALID",
                message: format!("registry source {:?} failed validation", source.id),
                issues,
            });
        }
    }
    Ok(file.sources)
}

fn save_registry_sources(path: &Path, sources: &[RegistrySource]) -> Result<(), ProjectError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| err("IO_ERROR", format!("creating {}: {e}", parent.display())))?;
    }
    let file = RegistrySourcesFile {
        format: REGISTRY_SOURCES_FORMAT.into(),
        sources: sources.to_vec(),
    };
    let mut json = serde_json::to_string_pretty(&file)
        .map_err(|e| err("REGISTRY_INVALID", format!("sources: {e}")))?;
    json.push('\n');
    atomic_write_bytes(path, json.as_bytes())
}

pub fn add_registry_source(
    path: &Path,
    source: RegistrySource,
) -> Result<Vec<RegistrySource>, ProjectError> {
    let issues = source.validate();
    if !issues.is_empty() {
        return Err(ProjectError {
            code: "REGISTRY_SOURCE_INVALID",
            message: "registry source failed validation".into(),
            issues,
        });
    }
    let mut sources = load_registry_sources(path)?;
    if sources.iter().any(|s| s.id == source.id) {
        return Err(err(
            "REGISTRY_SOURCE_EXISTS",
            format!("a registry source with id {:?} already exists", source.id),
        ));
    }
    sources.push(source);
    save_registry_sources(path, &sources)?;
    Ok(sources)
}

pub fn remove_registry_source(
    path: &Path,
    source_id: &str,
) -> Result<Vec<RegistrySource>, ProjectError> {
    let mut sources = load_registry_sources(path)?;
    let before = sources.len();
    sources.retain(|s| s.id != source_id);
    if sources.len() == before {
        return Err(err(
            "REGISTRY_SOURCE_NOT_FOUND",
            format!("no registry source with id {source_id:?}"),
        ));
    }
    save_registry_sources(path, &sources)?;
    Ok(sources)
}

// ---------------------------------------------------------------------------
// Fetching (explicit only; local offline or approved network)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryEntryView {
    pub entry: RegistryEntry,
    pub signature_status: SignatureStatus,
    /// False when the entry is on another channel than the source
    /// follows; such entries are listed but not installable here.
    pub installable: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryFetch {
    pub source: RegistrySource,
    pub index_name: String,
    pub index_sha256: String,
    pub signature_status: SignatureStatus,
    pub entries: Vec<RegistryEntryView>,
    pub warnings: Vec<String>,
}

fn http_get_capped(url: &str, cap: usize) -> Result<Vec<u8>, ProjectError> {
    if !is_allowed_remote_url(url) {
        return Err(err(
            "REGISTRY_URL_REFUSED",
            format!(
                "refusing to fetch {url:?}: only HTTPS without embedded credentials (plain HTTP only for loopback test servers)"
            ),
        ));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(60)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let response = agent.get(url).call().map_err(|e| {
        err(
            "REGISTRY_UNREACHABLE",
            format!("fetching registry from {url}: {e}"),
        )
    })?;
    let status = response.status().as_u16();
    let mut buf = Vec::new();
    response
        .into_body()
        .into_reader()
        .take((cap + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| err("REGISTRY_UNREACHABLE", format!("reading {url}: {e}")))?;
    if !(200..300).contains(&status) {
        return Err(err(
            "REGISTRY_HTTP_STATUS",
            format!("registry at {url} returned HTTP {status} (redirects are not followed)"),
        ));
    }
    if buf.len() > cap {
        return Err(err(
            "REGISTRY_TOO_LARGE",
            format!("response from {url} exceeds the {cap} byte limit"),
        ));
    }
    Ok(buf)
}

/// Resolve the index location: a local directory means
/// `<dir>/index.json`, a local file is used as-is, a remote
/// location is the index URL itself.
fn read_index_bytes(
    source: &RegistrySource,
    approve_network: bool,
) -> Result<Vec<u8>, ProjectError> {
    if source.is_remote() {
        if !approve_network {
            return Err(err(
                "REGISTRY_NETWORK_NOT_APPROVED",
                "fetching a remote registry index needs explicit network approval; nothing was downloaded",
            ));
        }
        return http_get_capped(source.location.trim(), MAX_INDEX_BYTES);
    }
    let path = PathBuf::from(source.location.trim());
    let index_path = if path.is_dir() {
        path.join(REGISTRY_INDEX_FILE)
    } else {
        path
    };
    let metadata = fs::metadata(&index_path).map_err(|e| {
        err(
            "REGISTRY_INDEX_NOT_FOUND",
            format!("reading {}: {e}", index_path.display()),
        )
    })?;
    if metadata.len() > MAX_INDEX_BYTES as u64 {
        return Err(err(
            "REGISTRY_TOO_LARGE",
            format!("registry index exceeds the {MAX_INDEX_BYTES} byte limit"),
        ));
    }
    fs::read(&index_path).map_err(|e| {
        err(
            "REGISTRY_INDEX_NOT_FOUND",
            format!("reading {}: {e}", index_path.display()),
        )
    })
}

/// Fetch and verify a registry index. Local sources are offline;
/// remote sources need `approve_network`. A failed index
/// signature is reported in the result (and blocks installs);
/// listing itself never installs or executes anything.
pub fn fetch_registry(
    source: &RegistrySource,
    approve_network: bool,
) -> Result<RegistryFetch, ProjectError> {
    let issues = source.validate();
    if !issues.is_empty() {
        return Err(ProjectError {
            code: "REGISTRY_SOURCE_INVALID",
            message: "registry source failed validation".into(),
            issues,
        });
    }
    let bytes = read_index_bytes(source, approve_network)?;
    let text = String::from_utf8(bytes.clone())
        .map_err(|_| err("REGISTRY_INDEX_INVALID", "registry index is not UTF-8"))?;
    let index = RegistryIndex::from_json(&text)?;
    let key = source.verification_key();
    let signature_status = verify_registry_index_signature(&index, key.as_deref());
    let mut warnings = Vec::new();
    if is_loopback_http(source.location.trim()) {
        warnings.push(
            "this source uses plain HTTP on a loopback host (local test server); do not use it for registries you do not run yourself".into(),
        );
    }
    if signature_status.status != "verified" {
        warnings.push(signature_status.detail.clone());
    }
    if source.require_signature && signature_status.status != "verified" {
        warnings.push(
            "this source requires verified signatures; installs are blocked until the index and entry signatures verify".into(),
        );
    }
    let entries = index
        .entries
        .iter()
        .map(|entry| {
            let entry_status = verify_registry_entry_signature(entry, key.as_deref());
            let installable = entry.channel == source.channel;
            let mut entry_warnings = Vec::new();
            if !installable {
                entry_warnings.push(format!(
                    "entry is on the {} channel; this source follows {} — listed for information, not installable here",
                    entry.channel, source.channel
                ));
            }
            if entry_status.status == "failed" {
                entry_warnings.push(entry_status.detail.clone());
            }
            RegistryEntryView {
                entry: entry.clone(),
                signature_status: entry_status,
                installable,
                warnings: entry_warnings,
            }
        })
        .collect();
    Ok(RegistryFetch {
        source: source.clone(),
        index_name: index.name.clone(),
        index_sha256: sha256_hex(&bytes),
        signature_status,
        entries,
        warnings,
    })
}

fn read_artifact_bytes(
    source: &RegistrySource,
    entry: &RegistryEntry,
    approve_network: bool,
) -> Result<Vec<u8>, ProjectError> {
    let url = entry.artifact.url.trim();
    if url.contains("://") {
        if !approve_network {
            return Err(err(
                "REGISTRY_NETWORK_NOT_APPROVED",
                "downloading a registry artifact needs explicit network approval; nothing was downloaded",
            ));
        }
        return http_get_capped(url, MAX_ARTIFACT_BYTES);
    }
    if source.is_remote() {
        if !approve_network {
            return Err(err(
                "REGISTRY_NETWORK_NOT_APPROVED",
                "downloading a registry artifact needs explicit network approval; nothing was downloaded",
            ));
        }
        let base = source.location.trim();
        let resolved = match base.rfind('/') {
            Some(pos) => format!("{}/{}", &base[..pos], url),
            None => url.to_string(),
        };
        return http_get_capped(&resolved, MAX_ARTIFACT_BYTES);
    }
    let location = PathBuf::from(source.location.trim());
    let root = if location.is_dir() {
        location
    } else {
        location
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    };
    let path = resolve_inside(&root, url)?;
    let metadata = fs::metadata(&path).map_err(|e| {
        err(
            "REGISTRY_ARTIFACT_NOT_FOUND",
            format!("reading {}: {e}", path.display()),
        )
    })?;
    if metadata.len() > MAX_ARTIFACT_BYTES as u64 {
        return Err(err(
            "REGISTRY_TOO_LARGE",
            format!("artifact exceeds the {MAX_ARTIFACT_BYTES} byte limit"),
        ));
    }
    fs::read(&path).map_err(|e| {
        err(
            "REGISTRY_ARTIFACT_NOT_FOUND",
            format!("reading {}: {e}", path.display()),
        )
    })
}

/// Download one artifact into the cache directory after verifying
/// size and SHA-256 against the index entry. A mismatch deletes
/// nothing and writes nothing.
pub fn download_registry_artifact(
    source: &RegistrySource,
    entry: &RegistryEntry,
    cache_dir: &Path,
    approve_network: bool,
) -> Result<PathBuf, ProjectError> {
    let bytes = read_artifact_bytes(source, entry, approve_network)?;
    if bytes.len() as u64 != entry.artifact.size {
        return Err(err(
            "REGISTRY_ARTIFACT_SIZE_MISMATCH",
            format!(
                "artifact for {} {} is {} bytes, index pins {} — refusing",
                entry.id,
                entry.version,
                bytes.len(),
                entry.artifact.size
            ),
        ));
    }
    let actual = sha256_hex(&bytes);
    if actual != entry.artifact.sha256.to_ascii_lowercase() {
        return Err(err(
            "REGISTRY_ARTIFACT_HASH_MISMATCH",
            format!(
                "artifact SHA-256 for {} {} does not match the index pin — refusing to install",
                entry.id, entry.version
            ),
        ));
    }
    fs::create_dir_all(cache_dir)
        .map_err(|e| err("IO_ERROR", format!("creating {}: {e}", cache_dir.display())))?;
    let file_name = format!("{}-{}.tar.gz", entry.id, entry.version);
    let dest = resolve_inside(cache_dir, &file_name)?;
    atomic_write_bytes(&dest, &bytes)?;
    Ok(dest)
}

// ---------------------------------------------------------------------------
// Install plan/apply (transactional package install underneath)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryInstallPlan {
    pub source: RegistrySource,
    pub entry: RegistryEntry,
    pub index_sha256: String,
    pub index_signature_status: SignatureStatus,
    pub entry_signature_status: SignatureStatus,
    pub artifact_path: String,
    pub artifact_sha256: String,
    pub trust_assessment: TrustAssessment,
    pub install_plan: InstallPlan,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

fn gate_signatures(
    source: &RegistrySource,
    index_status: &SignatureStatus,
    entry_status: &SignatureStatus,
) -> Result<(), ProjectError> {
    if index_status.status == "failed" {
        return Err(err(
            "REGISTRY_SIGNATURE_FAILED",
            "registry index signature verification failed; refusing to install",
        ));
    }
    if entry_status.status == "failed" {
        return Err(err(
            "REGISTRY_SIGNATURE_FAILED",
            "registry entry signature verification failed; refusing to install",
        ));
    }
    if source.require_signature
        && (index_status.status != "verified" || entry_status.status != "verified")
    {
        return Err(err(
            "REGISTRY_SIGNATURE_REQUIRED",
            format!(
                "this source requires verified signatures (index: {}, entry: {}); set the signing-key environment variable or use a signed registry",
                index_status.status, entry_status.status
            ),
        ));
    }
    Ok(())
}

/// Plan installing one registry entry: fetch the index, verify
/// signatures and channel, download the artifact into the cache,
/// verify its pinned hash/size, inspect the package, cross-check
/// manifest id/version/license against the entry, re-check the
/// declared trust against the payload, and produce the existing
/// transactional package install plan. Writes only the verified
/// artifact into the cache; installs and executes nothing.
#[allow(clippy::too_many_arguments)]
pub fn plan_registry_install(
    source: &RegistrySource,
    entry_id: &str,
    version: &str,
    cache_dir: &Path,
    install_root: &Path,
    approve_network: bool,
) -> Result<RegistryInstallPlan, ProjectError> {
    let fetch = fetch_registry(source, approve_network)?;
    let view = fetch
        .entries
        .iter()
        .find(|v| v.entry.id == entry_id && v.entry.version == version)
        .ok_or_else(|| {
            err(
                "REGISTRY_ENTRY_NOT_FOUND",
                format!("registry has no entry {entry_id} {version}"),
            )
        })?;
    if !view.installable {
        return Err(err(
            "REGISTRY_CHANNEL_MISMATCH",
            format!(
                "entry {entry_id} {version} is on the {} channel; this source follows {}",
                view.entry.channel, source.channel
            ),
        ));
    }
    gate_signatures(source, &fetch.signature_status, &view.signature_status)?;
    let entry = view.entry.clone();
    let artifact_path = download_registry_artifact(source, &entry, cache_dir, approve_network)?;
    let inspect = inspect_package(&artifact_path)?;
    if inspect.manifest.id != entry.id || inspect.manifest.version != entry.version {
        return Err(err(
            "REGISTRY_MANIFEST_MISMATCH",
            format!(
                "artifact manifest is {} {} but the index entry is {} {} — refusing",
                inspect.manifest.id, inspect.manifest.version, entry.id, entry.version
            ),
        ));
    }
    if inspect.signature_status.status == "failed" {
        return Err(err(
            "PACKAGE_SIGNATURE_FAILED",
            "package signature verification failed; refusing to install",
        ));
    }
    let paths: Vec<String> = inspect
        .manifest
        .files
        .iter()
        .map(|f| f.path.clone())
        .collect();
    // Declared trust is a claim; the payload decides. A sandboxed
    // claim for code is refused here, not downgraded silently.
    validate_trust_level(&entry.trust, &paths)?;
    let trust_assessment = assess_trust(&paths, Some(&inspect.manifest.license));
    let install_plan = plan_install(&artifact_path, install_root)?;
    let mut warnings = fetch.warnings.clone();
    warnings.extend(view.warnings.iter().cloned());
    warnings.extend(trust_assessment.warnings.iter().cloned());
    if inspect.manifest.license != entry.license {
        warnings.push(format!(
            "index declares license {:?} but the package manifest declares {:?}; the manifest is what ships",
            entry.license, inspect.manifest.license
        ));
    }
    Ok(RegistryInstallPlan {
        source: source.clone(),
        entry,
        index_sha256: fetch.index_sha256.clone(),
        index_signature_status: fetch.signature_status.clone(),
        entry_signature_status: view.signature_status.clone(),
        artifact_path: artifact_path.display().to_string(),
        artifact_sha256: inspect.archive_sha256.clone(),
        trust_assessment,
        install_plan,
        warnings,
    })
}

/// Apply a registry install plan. The cached artifact hash and
/// signature gates are re-checked (a fabricated or stale plan
/// cannot bypass them), code installed natively needs the K3
/// acknowledgement, and the write itself is the transactional
/// package install with backup/undo. Nothing is enabled in any
/// shell and no artifact code is executed.
pub fn apply_registry_install(
    plan: &RegistryInstallPlan,
    approve_overwrite: bool,
    acknowledge_unsandboxed: bool,
) -> Result<InstallReport, ProjectError> {
    gate_signatures(
        &plan.source,
        &plan.index_signature_status,
        &plan.entry_signature_status,
    )?;
    let artifact = PathBuf::from(&plan.artifact_path);
    let bytes = fs::read(&artifact).map_err(|e| {
        err(
            "REGISTRY_ARTIFACT_NOT_FOUND",
            format!("reading {}: {e}", artifact.display()),
        )
    })?;
    if sha256_hex(&bytes) != plan.entry.artifact.sha256.to_ascii_lowercase()
        || sha256_hex(&bytes) != plan.artifact_sha256
    {
        return Err(err(
            "REGISTRY_ARTIFACT_HASH_MISMATCH",
            "cached artifact no longer matches the index pin; plan again",
        ));
    }
    let inspect = inspect_package(&artifact)?;
    if inspect.manifest.id != plan.entry.id || inspect.manifest.version != plan.entry.version {
        return Err(err(
            "REGISTRY_MANIFEST_MISMATCH",
            "cached artifact manifest does not match the planned entry; plan again",
        ));
    }
    let paths: Vec<String> = inspect
        .manifest
        .files
        .iter()
        .map(|f| f.path.clone())
        .collect();
    validate_trust_level(&plan.entry.trust, &paths)?;
    let assessment = assess_trust(&paths, Some(&inspect.manifest.license));
    if assessment.has_code && plan.entry.trust == "native" && !acknowledge_unsandboxed {
        return Err(err(
            "TRUST_ACKNOWLEDGEMENT_REQUIRED",
            "this entry contains code and would install natively (unsandboxed once you enable it in its shell); explicit acknowledgement is required. Studio never enables or executes it.",
        ));
    }
    apply_install(&plan.install_plan, approve_overwrite)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::export_project_package;
    use crate::project::{Author, ProjectMeta, ProjectType};
    use crate::storage::create_project;
    use crate::theme::ThemeTokens;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "scarlix-registry-test-{label}-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const KEY: &[u8] = b"registry-test-shared-key-0123456789";

    /// Build a local registry fixture: one exported theme package
    /// under `artifacts/`, signed entry + signed index.
    fn make_registry(tmp: &TempDir) -> (PathBuf, RegistryIndex) {
        let project = tmp.path().join("project");
        let meta = ProjectMeta {
            id: "org.example.midnight-theme".into(),
            name: "Midnight".into(),
            description: Some("A dark theme".into()),
            version: "1.0.0".into(),
            project_type: ProjectType::Theme,
            license: Some("MIT".into()),
            authors: vec![Author {
                name: "Example Author".into(),
                url: None,
            }],
        };
        let tokens = ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap();
        create_project(&project, meta, tokens).unwrap();
        let registry_dir = tmp.path().join("registry");
        fs::create_dir_all(registry_dir.join("artifacts")).unwrap();
        let archive = registry_dir.join("artifacts/midnight-1.0.0.tar.gz");
        export_project_package(&project, &archive, &[], false).unwrap();
        let mut entry = registry_entry_for_package(
            &archive,
            "preset",
            "stable",
            "sandboxed",
            "artifacts/midnight-1.0.0.tar.gz",
        )
        .unwrap();
        sign_registry_entry(&mut entry, "example-registry", KEY).unwrap();
        let mut index = RegistryIndex {
            format: REGISTRY_FORMAT.into(),
            version: REGISTRY_VERSION.into(),
            name: "Example Registry".into(),
            description: None,
            entries: vec![entry],
            signature: None,
            extra: BTreeMap::new(),
        };
        sign_registry_index(&mut index, "example-registry", KEY).unwrap();
        write_index(&registry_dir, &index);
        (registry_dir, index)
    }

    fn write_index(dir: &Path, index: &RegistryIndex) {
        fs::write(
            dir.join(REGISTRY_INDEX_FILE),
            serde_json::to_string_pretty(index).unwrap(),
        )
        .unwrap();
    }

    fn local_source(dir: &Path) -> RegistrySource {
        RegistrySource {
            id: "org.example.registry".into(),
            name: "Example".into(),
            location: dir.display().to_string(),
            channel: "stable".into(),
            require_signature: false,
            signing_key_env: Some("SCARLIX_REGISTRY_TEST_KEY".into()),
            description: None,
        }
    }

    fn with_key<T>(f: impl FnOnce() -> T) -> T {
        // The key travels through a process-wide env var, so tests
        // using it must not run concurrently.
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var(
            "SCARLIX_REGISTRY_TEST_KEY",
            String::from_utf8(KEY.to_vec()).unwrap(),
        );
        let out = f();
        std::env::remove_var("SCARLIX_REGISTRY_TEST_KEY");
        out
    }

    #[test]
    fn local_registry_fetch_plan_apply_roundtrip() {
        let tmp = TempDir::new("roundtrip");
        let (dir, _index) = make_registry(&tmp);
        let source = local_source(&dir);
        with_key(|| {
            let fetch = fetch_registry(&source, false).unwrap();
            assert_eq!(fetch.signature_status.status, "verified");
            assert_eq!(fetch.entries.len(), 1);
            assert!(fetch.entries[0].installable);
            assert_eq!(fetch.entries[0].signature_status.status, "verified");

            let cache = tmp.path().join("cache");
            let root = tmp.path().join("installed");
            let plan = plan_registry_install(
                &source,
                "org.example.midnight-theme",
                "1.0.0",
                &cache,
                &root,
                false,
            )
            .unwrap();
            assert!(!plan.trust_assessment.has_code);
            let report = apply_registry_install(&plan, false, false).unwrap();
            assert!(Path::new(&report.install_dir)
                .join("theme/tokens.json")
                .is_file());
            assert!(Path::new(&report.record_path).is_file());
        });
    }

    #[test]
    fn tampered_entry_signature_is_refused() {
        let tmp = TempDir::new("bad-entry-sig");
        let (dir, mut index) = make_registry(&tmp);
        index.entries[0].name = "Forged Name".into();
        write_index(&dir, &index);
        let source = local_source(&dir);
        with_key(|| {
            let fetch = fetch_registry(&source, false).unwrap();
            assert_eq!(fetch.entries[0].signature_status.status, "failed");
            let err = plan_registry_install(
                &source,
                "org.example.midnight-theme",
                "1.0.0",
                &tmp.path().join("cache"),
                &tmp.path().join("installed"),
                false,
            )
            .unwrap_err();
            assert_eq!(err.code, "REGISTRY_SIGNATURE_FAILED");
        });
    }

    #[test]
    fn tampered_artifact_hash_is_refused() {
        let tmp = TempDir::new("bad-hash");
        let (dir, mut index) = make_registry(&tmp);
        // Re-sign an index whose pin does not match the artifact:
        // signature is valid, hash gate must still refuse.
        index.entries[0].artifact.sha256 = "0".repeat(64);
        sign_registry_entry(&mut index.entries[0], "example-registry", KEY).unwrap();
        sign_registry_index(&mut index, "example-registry", KEY).unwrap();
        write_index(&dir, &index);
        let source = local_source(&dir);
        with_key(|| {
            let err = plan_registry_install(
                &source,
                "org.example.midnight-theme",
                "1.0.0",
                &tmp.path().join("cache"),
                &tmp.path().join("installed"),
                false,
            )
            .unwrap_err();
            assert_eq!(err.code, "REGISTRY_ARTIFACT_HASH_MISMATCH");
            assert!(!tmp.path().join("installed").exists());
        });
    }

    #[test]
    fn require_signature_blocks_unsigned_registry() {
        let tmp = TempDir::new("require-sig");
        let (dir, mut index) = make_registry(&tmp);
        index.signature = None;
        index.entries[0].signature = None;
        write_index(&dir, &index);
        let mut source = local_source(&dir);
        source.require_signature = true;
        with_key(|| {
            let err = plan_registry_install(
                &source,
                "org.example.midnight-theme",
                "1.0.0",
                &tmp.path().join("cache"),
                &tmp.path().join("installed"),
                false,
            )
            .unwrap_err();
            assert_eq!(err.code, "REGISTRY_SIGNATURE_REQUIRED");
        });
    }

    #[test]
    fn channel_mismatch_lists_but_refuses_install() {
        let tmp = TempDir::new("channel");
        let (dir, _index) = make_registry(&tmp);
        let mut source = local_source(&dir);
        source.channel = "beta".into();
        with_key(|| {
            let fetch = fetch_registry(&source, false).unwrap();
            assert!(!fetch.entries[0].installable);
            let err = plan_registry_install(
                &source,
                "org.example.midnight-theme",
                "1.0.0",
                &tmp.path().join("cache"),
                &tmp.path().join("installed"),
                false,
            )
            .unwrap_err();
            assert_eq!(err.code, "REGISTRY_CHANNEL_MISMATCH");
        });
    }

    #[test]
    fn remote_fetch_needs_approval_and_https() {
        let mut source = local_source(Path::new("/nonexistent"));
        source.location = "https://registry.example.org/index.json".into();
        let err = fetch_registry(&source, false).unwrap_err();
        assert_eq!(err.code, "REGISTRY_NETWORK_NOT_APPROVED");
        source.location = "http://registry.example.org/index.json".into();
        assert!(!source.validate().is_empty());
        source.location = "https://user:secret@registry.example.org/index.json".into();
        assert!(!source.validate().is_empty());
        assert!(is_allowed_remote_url("http://127.0.0.1:8080/index.json"));
        assert!(!is_allowed_remote_url("http://192.168.1.10/index.json"));
    }

    #[test]
    fn sources_persist_add_remove() {
        let tmp = TempDir::new("sources");
        let path = tmp.path().join("config/registry-sources.json");
        let source = local_source(tmp.path());
        let sources = add_registry_source(&path, source.clone()).unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(load_registry_sources(&path).unwrap(), sources);
        let err = add_registry_source(&path, source).unwrap_err();
        assert_eq!(err.code, "REGISTRY_SOURCE_EXISTS");
        assert!(remove_registry_source(&path, "org.example.registry")
            .unwrap()
            .is_empty());
    }

    /// Local test registry server: loopback HTTP serving the index
    /// and artifact; fetch + install over the wire, offline.
    #[test]
    fn loopback_http_registry_server_roundtrip() {
        let tmp = TempDir::new("http");
        let (dir, _index) = make_registry(&tmp);
        let index_bytes = fs::read(dir.join(REGISTRY_INDEX_FILE)).unwrap();
        let artifact_bytes = fs::read(dir.join("artifacts/midnight-1.0.0.tar.gz")).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0u8; 4096];
                let read = stream.read(&mut request).unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..read]);
                let body: &[u8] = if request.contains("/artifacts/") {
                    &artifact_bytes
                } else {
                    &index_bytes
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(body).unwrap();
            }
        });
        let mut source = local_source(&dir);
        source.location = format!("http://127.0.0.1:{port}/index.json");
        with_key(|| {
            // Without approval nothing is fetched.
            assert_eq!(
                fetch_registry(&source, false).unwrap_err().code,
                "REGISTRY_NETWORK_NOT_APPROVED"
            );
            let fetch = fetch_registry(&source, true).unwrap();
            assert_eq!(fetch.signature_status.status, "verified");
            assert!(fetch
                .warnings
                .iter()
                .any(|w| w.contains("plain HTTP on a loopback")));
            let plan = plan_registry_install(
                &source,
                "org.example.midnight-theme",
                "1.0.0",
                &tmp.path().join("cache"),
                &tmp.path().join("installed"),
                true,
            )
            .unwrap();
            let report = apply_registry_install(&plan, false, false).unwrap();
            assert!(Path::new(&report.install_dir)
                .join("theme/tokens.json")
                .is_file());
        });
        server.join().unwrap();
    }
}
