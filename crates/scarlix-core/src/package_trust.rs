//! Trust levels, package signing and install-root doctor/rollback
//! (Milestone K3).
//!
//! Signing, honestly: no Ed25519 crate is part of this workspace's
//! dependency set, so Studio does not claim public-key signatures.
//! What it implements itself is HMAC-SHA256 (RFC 2104 construction
//! over the existing `sha2` crate) over the canonical package
//! manifest. An HMAC proves the package was produced by someone
//! holding the shared key — it does **not** prove a public publisher
//! identity the way an asymmetric signature would, and anyone with
//! the key can forge it. The UI and docs say exactly that. The key
//! is read from a named environment variable at sign/verify time,
//! never stored in a project, package or log.
//!
//! Trust levels for installing a component:
//! - `native` — trusted as-is. For a Noctalia plugin this means
//!   unsandboxed Luau code in the shell once the user enables it
//!   there; Studio itself never enables or executes it, and the
//!   install requires an explicit acknowledgement.
//! - `sandboxed` — only offered when it is real: data/appearance
//!   components with no code files. Luau plugin code cannot be
//!   sandboxed by Studio (Noctalia runs plugins as trusted code),
//!   so requesting `sandboxed` for code is refused with the limit
//!   named, not silently downgraded.
//! - `try-then-promote` — install into a staging area first, inspect
//!   or preview, then explicitly promote to the library or discard.
//!   Nothing is enabled or executed in either state.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::package::{PackageManifest, SignatureMetadata, INSTALL_RECORD_FILE};
use crate::storage::{resolve_inside, ProjectError};
use crate::transaction::{sha256_hex, Transaction, TransactionEntry};
use crate::validate::is_safe_relative_path;

pub const HMAC_ALGORITHM: &str = "hmac-sha256";
pub const DEFAULT_SIGNING_KEY_ENV: &str = "SCARLIX_PACKAGE_SIGNING_KEY";
/// Record file written by a plugin/component install (Milestone K1).
pub const COMPONENT_RECORD_FILE: &str = "scarlix-component-record.json";

// ---------------------------------------------------------------------------
// HMAC-SHA256 (own implementation over sha2; RFC 2104 / FIPS 198-1)
// ---------------------------------------------------------------------------

/// HMAC-SHA256 as lowercase hex. Keys longer than the 64-byte block
/// are hashed first, per RFC 2104.
pub fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    const BLOCK: usize = 64;
    let mut key_block = [0u8; BLOCK];
    if key.len() > BLOCK {
        let digest = Sha256::digest(key);
        key_block[..digest.len()].copy_from_slice(&digest);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(key_block.iter().map(|b| b ^ 0x36).collect::<Vec<_>>());
    inner.update(message);
    let inner_digest = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(key_block.iter().map(|b| b ^ 0x5c).collect::<Vec<_>>());
    outer.update(inner_digest);
    outer
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Constant-time comparison for MAC values (lengths are public).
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

/// Canonical bytes that get signed: the manifest JSON with sorted
/// keys and only the signature *value* blanked. Signer label and
/// algorithm are authenticated too, as are unknown manifest fields
/// (preserved via `extra`) — changing the signer after signing
/// fails verification (audit V11). Note: signatures produced before
/// this change no longer verify and must be re-signed.
pub fn canonical_manifest_bytes(manifest: &PackageManifest) -> Result<Vec<u8>, ProjectError> {
    let mut value = serde_json::to_value(manifest)
        .map_err(|e| ProjectError::new("PACKAGE_INVALID", format!("manifest: {e}")))?;
    if let Some(signature) = value
        .as_object_mut()
        .and_then(|object| object.get_mut("signature"))
        .and_then(|s| s.as_object_mut())
    {
        signature.insert("value".into(), serde_json::Value::String(String::new()));
    }
    serde_json::to_vec(&value)
        .map_err(|e| ProjectError::new("PACKAGE_INVALID", format!("manifest: {e}")))
}

/// Sign a manifest in place with HMAC-SHA256. The key is used for
/// this call only and is never stored anywhere by Studio.
pub fn sign_manifest(
    manifest: &mut PackageManifest,
    signer: &str,
    key: &[u8],
) -> Result<(), ProjectError> {
    if signer.trim().is_empty() {
        return Err(ProjectError::new(
            "PACKAGE_SIGN_INVALID",
            "signer label must not be empty",
        ));
    }
    if key.len() < 16 {
        return Err(ProjectError::new(
            "PACKAGE_SIGN_INVALID",
            "signing key is too short (at least 16 bytes); use a long random secret in the environment variable",
        ));
    }
    manifest.signature = Some(SignatureMetadata {
        algorithm: HMAC_ALGORITHM.into(),
        signer: signer.trim().to_string(),
        value: String::new(),
    });
    let canonical = canonical_manifest_bytes(manifest)?;
    let value = hmac_sha256_hex(key, &canonical);
    if let Some(signature) = &mut manifest.signature {
        signature.value = value;
    }
    Ok(())
}

/// Read a signing key from a named environment variable. Only the
/// variable *name* ever travels through the UI; the value is read
/// here, used, and dropped.
pub fn signing_key_from_env(env_name: &str) -> Result<Vec<u8>, ProjectError> {
    let name = env_name.trim();
    if !crate::ai::is_secret_env_name(name) {
        return Err(ProjectError::new(
            "PACKAGE_SIGN_INVALID",
            format!("signing key env {name:?} must be an uppercase name containing a KEY, TOKEN or SECRET segment"),
        ));
    }
    match std::env::var(name) {
        Ok(value) if !value.is_empty() => Ok(value.into_bytes()),
        _ => Err(ProjectError::new(
            "PACKAGE_SIGN_KEY_MISSING",
            format!(
                "environment variable {name} is not set; Studio reads the signing key only from the environment and never stores it"
            ),
        )),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureStatus {
    /// `unsigned`, `verified`, `failed`, `no-key` or
    /// `unsupported-algorithm`.
    pub status: String,
    pub algorithm: Option<String>,
    pub signer: Option<String>,
    /// Honest explanation of what the status does and does not prove.
    pub detail: String,
}

/// Verify a manifest signature. `key: None` reports `no-key` instead
/// of pretending a check happened.
pub fn verify_manifest_signature(
    manifest: &PackageManifest,
    key: Option<&[u8]>,
) -> SignatureStatus {
    let Some(signature) = &manifest.signature else {
        return SignatureStatus {
            status: "unsigned".into(),
            algorithm: None,
            signer: None,
            detail: "package carries no signature; checksums prove the archive matches its own manifest, not who produced it".into(),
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
            detail: "package is HMAC-signed but no verification key was supplied (set the key environment variable); not verified".into(),
        };
    };
    let canonical = match canonical_manifest_bytes(manifest) {
        Ok(bytes) => bytes,
        Err(e) => {
            return SignatureStatus {
                status: "failed".into(),
                algorithm: Some(signature.algorithm.clone()),
                signer: Some(signature.signer.clone()),
                detail: format!("manifest cannot be canonicalized: {}", e.message),
            }
        }
    };
    let expected = hmac_sha256_hex(key, &canonical);
    if mac_eq(&expected, &signature.value.to_ascii_lowercase()) {
        SignatureStatus {
            status: "verified".into(),
            algorithm: Some(signature.algorithm.clone()),
            signer: Some(signature.signer.clone()),
            detail: "HMAC-SHA256 verified: the manifest is unchanged and was produced by a holder of the shared key. This is not a public publisher identity — anyone with the key can sign.".into(),
        }
    } else {
        SignatureStatus {
            status: "failed".into(),
            algorithm: Some(signature.algorithm.clone()),
            signer: Some(signature.signer.clone()),
            detail: "HMAC-SHA256 verification FAILED: the manifest changed after signing or the key is wrong. Do not install.".into(),
        }
    }
}

// ---------------------------------------------------------------------------
// Trust levels
// ---------------------------------------------------------------------------

/// Data/appearance extensions that are honestly code-free. Anything
/// else — known code (Luau, QML, shell, `.desktop` Exec=, systemd
/// units, justfile/PKGBUILD), config formats that can carry command
/// hooks (KDL spawn, conf), extensionless files other than plain
/// docs, and unknown extensions — counts as code, so `sandboxed`
/// is never claimed for it (audit V11).
const DATA_EXTENSIONS: &[&str] = &[
    "json", "toml", "yaml", "yml", "md", "txt", "png", "jpg", "jpeg", "webp", "gif", "svg", "css",
    "xml", "csv", "ico", "bmp", "ppm", "license", "lock",
];
const DATA_FILENAMES: &[&str] = &[
    "license",
    "licence",
    "copying",
    "notice",
    "readme",
    "authors",
    "changelog",
    "news",
];

pub fn component_has_code(paths: &[String]) -> bool {
    paths.iter().any(|path| {
        let lower = path.to_ascii_lowercase();
        let filename = lower.rsplit('/').next().unwrap_or(&lower);
        if DATA_FILENAMES.contains(&filename) {
            return false;
        }
        match filename.rsplit_once('.') {
            Some((_, ext)) => !DATA_EXTENSIONS.contains(&ext),
            None => true,
        }
    })
}

/// Content-aware variant: shebang scripts and ELF binaries count as
/// code whatever their name.
pub fn component_content_has_code(paths: &[String], contents: &[&[u8]]) -> bool {
    component_has_code(paths)
        || contents
            .iter()
            .any(|bytes| bytes.starts_with(b"#!") || bytes.starts_with(b"\x7fELF"))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustAssessment {
    pub has_code: bool,
    /// Whether a real sandbox is available for this component.
    pub sandbox_available: bool,
    /// `native`, `sandboxed` or `try-then-promote`.
    pub recommended: String,
    pub warnings: Vec<String>,
}

/// Assess which trust levels are honestly available for a component.
pub fn assess_trust(paths: &[String], license: Option<&str>) -> TrustAssessment {
    let has_code = component_has_code(paths);
    let mut warnings = Vec::new();
    if has_code {
        warnings.push(
            "this component contains code (e.g. Luau). In Noctalia, plugins run as trusted, unsandboxed code with your user's access — installing and enabling one is equivalent to running a script you were given. Studio never enables or executes it; enabling happens in Noctalia, by you.".into(),
        );
        warnings.push(
            "sandboxed install is not available for code: Studio cannot sandbox Luau inside Noctalia, and it will not pretend otherwise. Use try-then-promote to inspect first, or native only if you trust the author.".into(),
        );
    }
    match license {
        None => warnings.push(
            "no license is declared for this component. A missing license is not a license grant — do not redistribute it, and treat its provenance as unknown.".into(),
        ),
        Some(license) => warnings.push(format!(
            "declared license: {license}. The license is the author's claim in the manifest; Studio does not verify it against the code."
        )),
    }
    TrustAssessment {
        has_code,
        sandbox_available: !has_code,
        recommended: if has_code {
            "try-then-promote".into()
        } else {
            "sandboxed".into()
        },
        warnings,
    }
}

/// Validate a requested trust level against what is honestly
/// available. Returns the normalized level.
pub fn validate_trust_level(level: &str, paths: &[String]) -> Result<String, ProjectError> {
    match level {
        "native" | "try-then-promote" => Ok(level.to_string()),
        "sandboxed" => {
            if component_has_code(paths) {
                Err(ProjectError::new(
                    "TRUST_SANDBOX_UNAVAILABLE",
                    "sandboxed install is not available for components containing code: Noctalia runs plugins as trusted, unsandboxed Luau and Studio cannot sandbox them. Choose try-then-promote to inspect first, or native with explicit acknowledgement.",
                ))
            } else {
                Ok(level.to_string())
            }
        }
        other => Err(ProjectError::new(
            "TRUST_LEVEL_INVALID",
            format!(
                "unknown trust level {other:?} (expected native, sandboxed or try-then-promote)"
            ),
        )),
    }
}

// ---------------------------------------------------------------------------
// Install-root doctor + rollback to the pre-Studio state
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledComponent {
    /// Directory holding the install record, relative to the root.
    pub install_dir: String,
    /// `package` or `component`.
    pub kind: String,
    pub id: String,
    pub version: String,
    pub trust_level: Option<String>,
    pub state: Option<String>,
    pub files: Vec<DoctorFileFinding>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorFileFinding {
    pub path: String,
    /// `ok`, `missing` or `modified`.
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallDoctorReport {
    pub install_root: String,
    pub healthy: bool,
    pub components: Vec<InstalledComponent>,
    /// Directories under the root that Studio did not install
    /// (informational; rollback never touches them).
    pub unmanaged: Vec<String>,
    pub warnings: Vec<String>,
}

struct RecordOnDisk {
    dir: PathBuf,
    kind: String,
    id: String,
    version: String,
    trust_level: Option<String>,
    state: Option<String>,
    files: Vec<(String, String)>, // (relative path, recorded sha256)
    record_file: &'static str,
}

fn parse_record(dir: &Path, record_file: &'static str) -> Option<RecordOnDisk> {
    let text = crate::storage::read_string_bounded(&dir.join(record_file), 4 * 1024 * 1024).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    // Malformed entries are not silently dropped (audit V11): the
    // record surfaces with a synthetic modified finding so doctor
    // reports it unhealthy instead of invisible.
    let mut malformed = false;
    let mut files = Vec::new();
    match value.get("files").and_then(|f| f.as_array()) {
        Some(entries) => {
            for f in entries {
                match (
                    f.get("path").and_then(|v| v.as_str()),
                    f.get("sha256").and_then(|v| v.as_str()),
                ) {
                    (Some(path), Some(hash)) if is_safe_relative_path(path) => {
                        files.push((path.to_string(), hash.to_string()));
                    }
                    _ => malformed = true,
                }
            }
        }
        None => malformed = true,
    }
    if malformed {
        files.push(("__malformed_record_entry__".into(), "0".repeat(64)));
    }
    let kind = if record_file == INSTALL_RECORD_FILE {
        "package"
    } else {
        "component"
    };
    Some(RecordOnDisk {
        dir: dir.to_path_buf(),
        kind: kind.into(),
        id: value
            .get("packageId")
            .or_else(|| value.get("namespaceId"))
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string(),
        version: value
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string(),
        trust_level: value
            .get("trustLevel")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        state: value
            .get("state")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        files,
        record_file,
    })
}

/// Find Studio install records under `root` (bounded depth; backup
/// directories are Studio bookkeeping and are skipped).
fn scan_records(root: &Path) -> Vec<RecordOnDisk> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<RecordOnDisk>) {
        if depth > 4 {
            return;
        }
        for record_file in [INSTALL_RECORD_FILE, COMPONENT_RECORD_FILE] {
            if dir.join(record_file).is_file() {
                if let Some(record) = parse_record(dir, record_file) {
                    out.push(record);
                }
                return; // an install dir's children are payload
            }
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_type().map(|t| t.is_dir()).unwrap_or(false)
                    && e.file_name() != ".scarlix-backups"
            })
            .map(|e| e.path())
            .collect();
        dirs.sort();
        for child in dirs {
            walk(&child, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    if root.is_dir() {
        walk(root, 0, &mut out);
    }
    out.sort_by(|a, b| a.dir.cmp(&b.dir));
    out
}

fn file_status(dir: &Path, relative: &str, recorded_sha256: &str) -> String {
    let path = dir.join(relative);
    if fs::symlink_metadata(&path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return "modified".into();
    }
    match fs::read(&path) {
        Ok(bytes) if sha256_hex(&bytes) == recorded_sha256 => "ok".into(),
        Ok(_) => "modified".into(),
        Err(_) => "missing".into(),
    }
}

/// Read-only doctor over everything Studio installed under `root`:
/// per-component file status plus unmanaged directories. Writes
/// nothing.
pub fn doctor_install_root(root: &Path) -> InstallDoctorReport {
    let records = scan_records(root);
    let mut healthy = true;
    let mut warnings = Vec::new();
    let components: Vec<InstalledComponent> = records
        .iter()
        .map(|record| {
            let files: Vec<DoctorFileFinding> = record
                .files
                .iter()
                .map(|(path, hash)| DoctorFileFinding {
                    path: path.clone(),
                    status: file_status(&record.dir, path, hash),
                })
                .collect();
            if files.iter().any(|f| f.status != "ok") {
                healthy = false;
            }
            InstalledComponent {
                install_dir: record
                    .dir
                    .strip_prefix(root)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| record.dir.display().to_string()),
                kind: record.kind.clone(),
                id: record.id.clone(),
                version: record.version.clone(),
                trust_level: record.trust_level.clone(),
                state: record.state.clone(),
                files,
            }
        })
        .collect();
    if components.is_empty() {
        warnings.push(
            "no Studio install records found under this root; nothing here was installed by Studio (or records were removed)".into(),
        );
    }
    // Unmanaged = top-level entries that contain no record at all.
    let mut unmanaged = Vec::new();
    if let Ok(entries) = fs::read_dir(root) {
        let mut names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        for name in names {
            let covered = records.iter().any(|r| {
                r.dir
                    .strip_prefix(root)
                    .map(|rel| {
                        rel.components()
                            .next()
                            .map(|c| c.as_os_str() == name.as_str())
                    })
                    .unwrap_or(Some(false))
                    .unwrap_or(false)
            });
            if !covered {
                unmanaged.push(name);
            }
        }
    }
    InstallDoctorReport {
        install_root: root.display().to_string(),
        healthy,
        components,
        unmanaged,
        warnings,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RollbackComponentPlan {
    pub install_dir: String,
    pub kind: String,
    pub id: String,
    pub version: String,
    pub files: Vec<DoctorFileFinding>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreStudioRollbackPlan {
    pub install_root: String,
    pub components: Vec<RollbackComponentPlan>,
    pub needs_modified_approval: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreStudioRollbackReport {
    pub install_root: String,
    pub removed_components: Vec<String>,
    pub deleted_files: usize,
    pub warnings: Vec<String>,
}

/// Plan removing everything Studio installed under `root`, returning
/// it to the pre-Studio state. Only recorded files are ever deleted;
/// unmanaged files stay, and each component's deletion runs as a
/// transaction with backup (undoable via the transaction pipeline).
pub fn plan_pre_studio_rollback(root: &Path) -> PreStudioRollbackPlan {
    let doctor = doctor_install_root(root);
    let needs_modified_approval = doctor
        .components
        .iter()
        .any(|c| c.files.iter().any(|f| f.status == "modified"));
    let mut warnings = vec![
        "rollback deletes only files Studio recorded at install time; unmanaged files and transaction backups remain untouched".into(),
    ];
    if needs_modified_approval {
        warnings.push(
            "some installed files were modified since install; deleting them needs explicit approval".into(),
        );
    }
    PreStudioRollbackPlan {
        install_root: root.display().to_string(),
        components: doctor
            .components
            .into_iter()
            .map(|c| RollbackComponentPlan {
                install_dir: c.install_dir,
                kind: c.kind,
                id: c.id,
                version: c.version,
                files: c.files,
            })
            .collect(),
        needs_modified_approval,
        warnings,
    }
}

/// Apply a pre-Studio rollback plan. Re-plans first; a changed state
/// makes the plan stale and is refused.
pub fn apply_pre_studio_rollback(
    plan: &PreStudioRollbackPlan,
    approve_modified: bool,
) -> Result<PreStudioRollbackReport, ProjectError> {
    let root = PathBuf::from(&plan.install_root);
    let fresh = plan_pre_studio_rollback(&root);
    if fresh.components != plan.components {
        return Err(ProjectError::new(
            "PACKAGE_PLAN_STALE",
            "installed state changed since the rollback plan was made; plan again",
        ));
    }
    if fresh.needs_modified_approval && !approve_modified {
        return Err(ProjectError::new(
            "PACKAGE_UNINSTALL_MODIFIED_NOT_APPROVED",
            "modified installed files would be deleted; explicit approval is required",
        ));
    }
    let records = scan_records(&root);
    let mut removed_components = Vec::new();
    let mut deleted_files = 0usize;
    let mut warnings = Vec::new();
    for record in &records {
        let present: Vec<&(String, String)> = record
            .files
            .iter()
            .filter(|(path, _)| record.dir.join(path).is_file())
            .collect();
        let record_present = record.dir.join(record.record_file).is_file();
        let transaction = if present.is_empty() && !record_present {
            None
        } else {
            let mut entries: Vec<TransactionEntry> = present
                .iter()
                .map(|(path, _)| {
                    let current = fs::read(record.dir.join(path)).map(|b| sha256_hex(&b)).ok();
                    TransactionEntry {
                        path: path.clone(),
                        existed_before: true,
                        before_hash: current,
                        after_hash: None,
                    }
                })
                .collect();
            if record_present {
                entries.push(TransactionEntry {
                    path: record.record_file.into(),
                    existed_before: true,
                    before_hash: fs::read(record.dir.join(record.record_file))
                        .map(|b| sha256_hex(&b))
                        .ok(),
                    after_hash: None,
                });
            }
            Some(Transaction::begin(
                &record.dir,
                "pre-studio-rollback",
                entries,
            )?)
        };
        let delete_all = |deleted: &mut usize| -> Result<(), ProjectError> {
            for (path, _) in &record.files {
                let dest = resolve_inside(&record.dir, path)?;
                if dest.is_file() {
                    fs::remove_file(&dest).map_err(|e| {
                        ProjectError::new("IO_ERROR", format!("deleting {}: {e}", dest.display()))
                    })?;
                    *deleted += 1;
                }
            }
            let record_path = record.dir.join(record.record_file);
            if record_path.is_file() {
                fs::remove_file(&record_path).map_err(|e| {
                    ProjectError::new(
                        "IO_ERROR",
                        format!("deleting {}: {e}", record_path.display()),
                    )
                })?;
            }
            Ok(())
        };
        if let Err(error) = delete_all(&mut deleted_files) {
            if let Some(tx) = &transaction {
                if let Err(rollback_error) = tx.rollback() {
                    return Err(ProjectError::new(
                        "PACKAGE_ROLLBACK_FAILED",
                        format!(
                            "rollback failed ({error}) and restoring also failed ({rollback_error}); backup is in {}",
                            tx.backup_dir.display()
                        ),
                    ));
                }
            }
            return Err(error);
        }
        if let Some(tx) = &transaction {
            if let Err(commit_error) = tx.commit() {
                return Err(match tx.rollback() {
                    Ok(()) => ProjectError::new(
                        "PACKAGE_COMMIT_FAILED",
                        format!(
                            "rollback bookkeeping failed ({commit_error}); deleted files were restored"
                        ),
                    ),
                    Err(rollback_error) => ProjectError::new(
                        "PACKAGE_ROLLBACK_FAILED",
                        format!(
                            "rollback bookkeeping failed ({commit_error}) and restoring also failed ({rollback_error}); backup is in {}",
                            tx.backup_dir.display()
                        ),
                    ),
                });
            }
        }
        // Remove now-empty payload directories bottom-up; the install
        // dir itself remains while it holds the rollback backup.
        let mut parents: Vec<PathBuf> = record
            .files
            .iter()
            .filter_map(|(path, _)| record.dir.join(path).parent().map(Path::to_path_buf))
            .collect();
        parents.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
        parents.dedup();
        for parent in parents {
            let mut dir = parent.as_path();
            while dir != record.dir && dir.starts_with(&record.dir) {
                if fs::remove_dir(dir).is_err() {
                    break;
                }
                match dir.parent() {
                    Some(next) => dir = next,
                    None => break,
                }
            }
        }
        if fs::remove_dir(&record.dir).is_err() {
            warnings.push(format!(
                "{} remains: it holds the rollback backup (undo) and/or unmanaged files, left untouched",
                record.dir.display()
            ));
        }
        removed_components.push(format!("{} {}", record.id, record.version));
    }
    Ok(PreStudioRollbackReport {
        install_root: plan.install_root.clone(),
        removed_components,
        deleted_files,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::PackageFileEntry;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "scarlix-trust-test-{label}-{}-{}",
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

    fn manifest() -> PackageManifest {
        PackageManifest {
            manifest_version: "1.0.0".into(),
            format: "scarlix.package".into(),
            id: "org.example.midnight-theme".into(),
            name: "Midnight".into(),
            version: "1.0.0".into(),
            description: None,
            license: "MIT".into(),
            author: "Example".into(),
            publisher: None,
            sudp_compatibility: "1.0.0".into(),
            sdk_compatibility: ">=1.0.0 <2.0.0".into(),
            targets: Vec::new(),
            permissions: Vec::new(),
            files: vec![PackageFileEntry {
                path: "project.sudp.json".into(),
                sha256: "0".repeat(64),
                size: 2,
            }],
            lockfile: None,
            signature: None,
            extra: Default::default(),
        }
    }

    #[test]
    fn hmac_matches_rfc4231_test_case_1() {
        // RFC 4231 test case 1: key = 0x0b * 20, data = "Hi There".
        let key = vec![0x0bu8; 20];
        assert_eq!(
            hmac_sha256_hex(&key, b"Hi There"),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        // Long-key path (RFC 4231 test case 6, key = 0xaa * 131).
        let key = vec![0xaau8; 131];
        assert_eq!(
            hmac_sha256_hex(
                &key,
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            ),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn sign_verify_round_trip_and_tamper_detection() {
        let key = b"a-long-random-shared-secret";
        let mut m = manifest();
        assert_eq!(verify_manifest_signature(&m, Some(key)).status, "unsigned");
        sign_manifest(&mut m, "example-author", key).unwrap();
        assert_eq!(m.signature.as_ref().unwrap().algorithm, "hmac-sha256");
        assert_eq!(verify_manifest_signature(&m, Some(key)).status, "verified");
        assert_eq!(verify_manifest_signature(&m, None).status, "no-key");
        assert_eq!(
            verify_manifest_signature(&m, Some(b"wrong-key-wrong-key")).status,
            "failed"
        );
        // Tampering with the signer label breaks verification (V11).
        let mut m_signer = m.clone();
        m_signer.signature.as_mut().unwrap().signer = "mallory".into();
        assert_eq!(
            verify_manifest_signature(&m_signer, Some(key)).status,
            "failed"
        );
        // Tampering with any signed field breaks verification.
        m.version = "9.9.9".into();
        assert_eq!(verify_manifest_signature(&m, Some(key)).status, "failed");
        // Short keys are refused at signing time.
        let mut m2 = manifest();
        assert_eq!(
            sign_manifest(&mut m2, "x", b"short").unwrap_err().code,
            "PACKAGE_SIGN_INVALID"
        );
        // Unknown algorithms are reported, never claimed verified.
        let mut m3 = manifest();
        m3.signature = Some(SignatureMetadata {
            algorithm: "ed25519".into(),
            signer: "someone".into(),
            value: "AAAA".into(),
        });
        assert_eq!(
            verify_manifest_signature(&m3, Some(key)).status,
            "unsupported-algorithm"
        );
    }

    #[test]
    fn trust_levels_are_honest_about_sandboxing() {
        let code = vec!["plugin.toml".to_string(), "widget.luau".to_string()];
        let assessment = assess_trust(&code, Some("GPL-3.0-only"));
        assert!(assessment.has_code);
        assert!(!assessment.sandbox_available);
        assert_eq!(assessment.recommended, "try-then-promote");
        assert!(assessment
            .warnings
            .iter()
            .any(|w| w.contains("unsandboxed")));
        assert_eq!(
            validate_trust_level("sandboxed", &code).unwrap_err().code,
            "TRUST_SANDBOX_UNAVAILABLE"
        );
        assert_eq!(validate_trust_level("native", &code).unwrap(), "native");

        let data = vec!["theme/tokens.json".to_string(), "README.md".to_string()];
        let assessment = assess_trust(&data, None);
        assert!(!assessment.has_code);
        assert!(assessment.sandbox_available);
        assert_eq!(assessment.recommended, "sandboxed");
        assert!(assessment
            .warnings
            .iter()
            .any(|w| w.contains("no license is declared")));
        assert_eq!(
            validate_trust_level("sandboxed", &data).unwrap(),
            "sandboxed"
        );
        assert_eq!(
            validate_trust_level("yolo", &data).unwrap_err().code,
            "TRUST_LEVEL_INVALID"
        );
        for code_path in [
            "shell.qml",
            "app.desktop",
            "unit.service",
            "justfile",
            "PKGBUILD",
            "run-me",
            "config.kdl",
        ] {
            assert!(component_has_code(&[code_path.to_string()]), "{code_path}");
        }
        assert!(component_content_has_code(
            &["data.json".to_string()],
            &[b"#!/bin/sh\nevil".as_slice()]
        ));
    }

    fn write_install(root: &Path, rel: &str, record_file: &str, id_key: &str, id: &str) {
        let dir = root.join(rel);
        fs::create_dir_all(dir.join("theme")).unwrap();
        fs::write(dir.join("theme/tokens.json"), "{}").unwrap();
        let record = serde_json::json!({
            "format": "test",
            id_key: id,
            "version": "1.0.0",
            "files": [{
                "path": "theme/tokens.json",
                "sha256": sha256_hex(b"{}"),
                "size": 2
            }]
        });
        fs::write(
            dir.join(record_file),
            serde_json::to_string_pretty(&record).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn doctor_and_pre_studio_rollback() {
        let tmp = TempDir::new("doctor");
        let root = tmp.path().join("packages");
        write_install(
            &root,
            "org.example.theme/1.0.0",
            INSTALL_RECORD_FILE,
            "packageId",
            "org.example.theme",
        );
        write_install(
            &root,
            "author.plugin/2.0.0",
            COMPONENT_RECORD_FILE,
            "namespaceId",
            "author.plugin",
        );
        // Unmanaged user content must survive everything.
        fs::create_dir_all(root.join("my-own-stuff")).unwrap();
        fs::write(root.join("my-own-stuff/keep.txt"), "keep").unwrap();

        let doctor = doctor_install_root(&root);
        assert!(doctor.healthy, "{doctor:?}");
        assert_eq!(doctor.components.len(), 2);
        assert_eq!(doctor.unmanaged, vec!["my-own-stuff".to_string()]);

        // Modify one installed file: doctor flags it, rollback needs
        // explicit approval to delete it.
        fs::write(
            root.join("author.plugin/2.0.0/theme/tokens.json"),
            "{\"x\":1}",
        )
        .unwrap();
        let doctor = doctor_install_root(&root);
        assert!(!doctor.healthy);
        let plan = plan_pre_studio_rollback(&root);
        assert!(plan.needs_modified_approval);
        assert_eq!(
            apply_pre_studio_rollback(&plan, false).unwrap_err().code,
            "PACKAGE_UNINSTALL_MODIFIED_NOT_APPROVED"
        );
        let report = apply_pre_studio_rollback(&plan, true).unwrap();
        assert_eq!(report.removed_components.len(), 2);
        assert_eq!(report.deleted_files, 2);
        assert!(!root
            .join("org.example.theme/1.0.0/theme/tokens.json")
            .exists());
        assert!(!root.join("author.plugin/2.0.0/theme/tokens.json").exists());
        assert_eq!(
            fs::read_to_string(root.join("my-own-stuff/keep.txt")).unwrap(),
            "keep"
        );
        // Backups remain for undo; doctor now finds no records.
        let doctor = doctor_install_root(&root);
        assert!(doctor.components.is_empty());
    }
}
