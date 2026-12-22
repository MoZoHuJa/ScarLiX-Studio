//! Package Manager (guide section 14, Milestone F): package format,
//! deterministic export, inspection, and plan/apply install and
//! uninstall into a user-chosen directory.
//!
//! Format choice: `.tar.gz` (ustar entries + gzip). It is inspectable
//! with standard tools, needs no central directory trust, and with
//! normalized headers (sorted entries, zero mtime/uid/gid, fixed mode,
//! gzip mtime 0) the same project exports byte-for-byte identical
//! archives. Payload lives under `project/`; `scarlix-package.json`
//! at the archive root is the package manifest with SHA-256 checksums
//! of every payload file.
//!
//! Safety rules enforced here, not trusted to callers:
//! - an archive is untrusted input: absolute paths, `..` traversal,
//!   backslashes, symlinks/hardlinks and other non-regular entries are
//!   refused; entry count and sizes are capped; payload must match
//!   the manifest exactly (paths, sizes, checksums);
//! - inspection never extracts and never executes anything;
//! - install and uninstall are two-stage plan/apply (ADR-004 style):
//!   the plan shows publisher, permissions and file changes, apply
//!   re-verifies the archive hash and destination state, replacing
//!   files or deleting modified files needs explicit approval;
//! - install writes only inside `<root>/<package-id>/<version>` in a
//!   user directory, atomically per file, and records exactly which
//!   files it installed; uninstall deletes only recorded files;
//! - `signature` metadata may be present in a manifest but is NOT
//!   verified by this version; inspection says so in a warning rather
//!   than pretending a trust check happened.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::permissions::is_known_permission;
use crate::storage::{atomic_write_bytes, open_project, resolve_inside, ProjectError};
use crate::validate::{is_reverse_id, is_safe_relative_path, is_semver, ValidationError};

pub const PACKAGE_MANIFEST_FILE: &str = "scarlix-package.json";
pub const INSTALL_RECORD_FILE: &str = "scarlix-install-record.json";
pub const PACKAGE_FORMAT: &str = "scarlix.package";
pub const PACKAGE_MANIFEST_VERSION: &str = "1.0.0";
pub const SDK_COMPATIBILITY: &str = ">=1.0.0 <2.0.0";
const PAYLOAD_PREFIX: &str = "project/";

const MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageTarget {
    pub adapter_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_constraint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageFileEntry {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

/// Optional signature metadata. Present for forward compatibility;
/// this version does not verify signatures and says so on inspect.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignatureMetadata {
    pub algorithm: String,
    pub signer: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageManifest {
    pub manifest_version: String,
    pub format: String,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub license: String,
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    pub sudp_compatibility: String,
    pub sdk_compatibility: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<PackageTarget>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
    pub files: Vec<PackageFileEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<SignatureMetadata>,
}

impl PackageManifest {
    pub fn from_json(text: &str) -> Result<Self, ValidationError> {
        serde_json::from_str(text)
            .map_err(|e| ValidationError::new("package", format!("invalid JSON ({e})")))
    }

    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        let mut err = |path: &str, message: String| {
            errors.push(ValidationError::new(path, message));
        };
        if self.manifest_version != PACKAGE_MANIFEST_VERSION {
            err(
                "manifestVersion",
                format!(
                    "unsupported package manifest version {:?} (expected {PACKAGE_MANIFEST_VERSION})",
                    self.manifest_version
                ),
            );
        }
        if self.format != PACKAGE_FORMAT {
            err("format", format!("must be {PACKAGE_FORMAT:?}"));
        }
        if !is_reverse_id(&self.id) {
            err("id", format!("invalid reverse-domain id {:?}", self.id));
        }
        if self.name.trim().is_empty() {
            err("name", "required".into());
        }
        if !is_semver(&self.version) {
            err("version", format!("invalid semver {:?}", self.version));
        }
        if self.license.trim().is_empty() {
            err("license", "required".into());
        }
        if self.author.trim().is_empty() {
            err("author", "required".into());
        }
        if self.sudp_compatibility.trim().is_empty() {
            err("sudpCompatibility", "required".into());
        }
        if self.sdk_compatibility.trim().is_empty() {
            err("sdkCompatibility", "required".into());
        }
        for (i, target) in self.targets.iter().enumerate() {
            if !is_reverse_id(&target.adapter_id) {
                err(
                    &format!("targets[{i}].adapterId"),
                    format!("invalid id {:?}", target.adapter_id),
                );
            }
        }
        for permission in &self.permissions {
            if !is_known_permission(permission) {
                err("permissions", format!("unknown permission {permission:?}"));
            }
        }
        if self.files.is_empty() {
            err("files", "package must contain at least one file".into());
        }
        let mut seen = std::collections::BTreeSet::new();
        for (i, file) in self.files.iter().enumerate() {
            if !is_safe_relative_path(&file.path) {
                err(
                    &format!("files[{i}].path"),
                    format!("must be a safe relative path, got {:?}", file.path),
                );
            }
            if file.path == INSTALL_RECORD_FILE {
                err(
                    &format!("files[{i}].path"),
                    format!("{INSTALL_RECORD_FILE} is reserved for the install record"),
                );
            }
            if !seen.insert(file.path.clone()) {
                err(
                    &format!("files[{i}].path"),
                    format!("duplicate file path {:?}", file.path),
                );
            }
            if file.sha256.len() != 64 || !file.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
                err(
                    &format!("files[{i}].sha256"),
                    "must be a 64-character hex SHA-256".into(),
                );
            }
            if file.size > MAX_FILE_BYTES {
                err(
                    &format!("files[{i}].size"),
                    format!("file exceeds the {MAX_FILE_BYTES} byte limit"),
                );
            }
        }
        if let Some(signature) = &self.signature {
            if signature.algorithm.trim().is_empty()
                || signature.signer.trim().is_empty()
                || signature.value.trim().is_empty()
            {
                err(
                    "signature",
                    "algorithm, signer and value must all be non-empty".into(),
                );
            }
        }
        errors
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageInspect {
    pub archive_path: String,
    pub archive_sha256: String,
    pub archive_size: u64,
    pub manifest: PackageManifest,
    pub file_count: usize,
    pub total_size: u64,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageExportReport {
    pub archive_path: String,
    pub archive_sha256: String,
    pub archive_size: u64,
    pub manifest: PackageManifest,
}

struct PackageData {
    inspect: PackageInspect,
    payload: BTreeMap<String, Vec<u8>>,
}

fn unsafe_archive(message: impl Into<String>) -> ProjectError {
    ProjectError::new("PACKAGE_ARCHIVE_UNSAFE", message)
}

/// Collect the payload files of a project: manifest, theme, and the
/// widget/plugin/asset paths the manifest references (directories
/// recursively). Symlinks are refused; nothing unreferenced is packed.
fn collect_payload(project_dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, ProjectError> {
    let data = open_project(project_dir)?;
    let manifest = &data.manifest;
    let mut referenced: Vec<String> = vec![crate::storage::MANIFEST_FILE.to_string()];
    if let Some(theme) = &manifest.content.theme {
        referenced.push(theme.clone());
    }
    referenced.extend(manifest.content.widgets.iter().cloned());
    referenced.extend(manifest.content.plugins.iter().cloned());
    referenced.extend(manifest.assets.iter().cloned());

    let mut payload: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut total: u64 = 0;
    for relative in referenced {
        let path = resolve_inside(project_dir, &relative)?;
        collect_path(project_dir, &relative, &path, &mut payload, &mut total)?;
    }
    if payload.len() > MAX_ENTRIES {
        return Err(ProjectError::new(
            "PACKAGE_TOO_LARGE",
            format!("project has more than {MAX_ENTRIES} files to package"),
        ));
    }
    Ok(payload)
}

fn collect_path(
    project_dir: &Path,
    relative: &str,
    path: &Path,
    payload: &mut BTreeMap<String, Vec<u8>>,
    total: &mut u64,
) -> Result<(), ProjectError> {
    let metadata = fs::symlink_metadata(path).map_err(|e| {
        ProjectError::new(
            "PACKAGE_FILE_MISSING",
            format!("referenced project path {relative:?} cannot be read: {e}"),
        )
    })?;
    if metadata.file_type().is_symlink() {
        return Err(ProjectError::new(
            "PACKAGE_SYMLINK_REFUSED",
            format!("refusing to package symlinked path {relative:?}"),
        ));
    }
    if metadata.is_dir() {
        let mut entries: Vec<_> = fs::read_dir(path)
            .map_err(|e| ProjectError::new("IO_ERROR", format!("reading {relative:?}: {e}")))?
            .collect::<Result<_, _>>()
            .map_err(|e| ProjectError::new("IO_ERROR", format!("reading {relative:?}: {e}")))?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let child_relative = format!(
                "{}/{}",
                relative.trim_end_matches('/'),
                entry.file_name().to_string_lossy()
            );
            let child_path = resolve_inside(project_dir, &child_relative)?;
            collect_path(project_dir, &child_relative, &child_path, payload, total)?;
        }
        return Ok(());
    }
    if !metadata.is_file() {
        return Err(ProjectError::new(
            "PACKAGE_FILE_MISSING",
            format!("referenced project path {relative:?} is not a regular file"),
        ));
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err(ProjectError::new(
            "PACKAGE_TOO_LARGE",
            format!("{relative:?} exceeds the {MAX_FILE_BYTES} byte per-file limit"),
        ));
    }
    *total += metadata.len();
    if *total > MAX_TOTAL_BYTES {
        return Err(ProjectError::new(
            "PACKAGE_TOO_LARGE",
            format!("project payload exceeds the {MAX_TOTAL_BYTES} byte limit"),
        ));
    }
    let bytes = fs::read(path)
        .map_err(|e| ProjectError::new("IO_ERROR", format!("reading {relative:?}: {e}")))?;
    payload.insert(relative.to_string(), bytes);
    Ok(())
}

fn build_archive(
    manifest: &PackageManifest,
    payload: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, ProjectError> {
    let manifest_json = {
        let mut text = serde_json::to_string_pretty(manifest)
            .map_err(|e| ProjectError::new("PACKAGE_INVALID", format!("manifest: {e}")))?;
        text.push('\n');
        text
    };
    let encoder = flate2::GzBuilder::new()
        .mtime(0)
        .write(Vec::new(), flate2::Compression::default());
    let mut builder = tar::Builder::new(encoder);
    append_entry(
        &mut builder,
        PACKAGE_MANIFEST_FILE,
        manifest_json.as_bytes(),
    )?;
    for (path, bytes) in payload {
        append_entry(&mut builder, &format!("{PAYLOAD_PREFIX}{path}"), bytes)?;
    }
    let encoder = builder
        .into_inner()
        .map_err(|e| ProjectError::new("IO_ERROR", format!("finishing archive: {e}")))?;
    encoder
        .finish()
        .map_err(|e| ProjectError::new("IO_ERROR", format!("finishing gzip: {e}")))
}

fn append_entry<W: Write>(
    builder: &mut tar::Builder<W>,
    path: &str,
    bytes: &[u8],
) -> Result<(), ProjectError> {
    let mut header = tar::Header::new_gnu();
    header.set_size(bytes.len() as u64);
    header.set_mode(0o644);
    header.set_mtime(0);
    header.set_uid(0);
    header.set_gid(0);
    header.set_entry_type(tar::EntryType::Regular);
    builder
        .append_data(&mut header, path, bytes)
        .map_err(|e| ProjectError::new("IO_ERROR", format!("archiving {path}: {e}")))
}

/// Export the project in `project_dir` as a deterministic package
/// archive at `dest_file`. Refuses to overwrite without approval and
/// refuses a destination inside the project itself.
pub fn export_project_package(
    project_dir: &Path,
    dest_file: &Path,
    permissions: &[String],
    approve_overwrite: bool,
) -> Result<PackageExportReport, ProjectError> {
    let data = open_project(project_dir)?;
    let meta = &data.manifest.project;
    let license = meta.license.clone().ok_or_else(|| {
        ProjectError::new(
            "PACKAGE_LICENSE_MISSING",
            "project manifest has no license; set one before packaging",
        )
    })?;
    for permission in permissions {
        if !is_known_permission(permission) {
            return Err(ProjectError::new(
                "PACKAGE_INVALID",
                format!("unknown permission {permission:?}"),
            ));
        }
    }
    if let (Ok(project_abs), Some(dest_parent)) = (
        project_dir.canonicalize(),
        dest_file.parent().and_then(|p| p.canonicalize().ok()),
    ) {
        if dest_parent.starts_with(&project_abs) {
            return Err(ProjectError::new(
                "PACKAGE_DEST_INVALID",
                "package destination must not be inside the project directory",
            ));
        }
    }
    if dest_file.exists() && !approve_overwrite {
        return Err(ProjectError::new(
            "PACKAGE_EXPORT_EXISTS",
            format!(
                "{} already exists; explicit approval is required to replace it",
                dest_file.display()
            ),
        ));
    }

    let payload = collect_payload(project_dir)?;
    let files: Vec<PackageFileEntry> = payload
        .iter()
        .map(|(path, bytes)| PackageFileEntry {
            path: path.clone(),
            sha256: sha256_hex(bytes),
            size: bytes.len() as u64,
        })
        .collect();
    let author = meta
        .authors
        .first()
        .map(|a| a.name.clone())
        .unwrap_or_else(|| "unknown".to_string());
    let manifest = PackageManifest {
        manifest_version: PACKAGE_MANIFEST_VERSION.into(),
        format: PACKAGE_FORMAT.into(),
        id: meta.id.clone(),
        name: meta.name.clone(),
        version: meta.version.clone(),
        description: meta.description.clone(),
        license,
        publisher: Some(author.clone()),
        author,
        sudp_compatibility: data.manifest.format_version.clone(),
        sdk_compatibility: SDK_COMPATIBILITY.into(),
        targets: data
            .manifest
            .targets
            .iter()
            .map(|t| PackageTarget {
                adapter_id: t.adapter_id.clone(),
                version_constraint: t.version_constraint.clone(),
            })
            .collect(),
        permissions: permissions.to_vec(),
        files,
        signature: None,
    };
    let issues = manifest.validate();
    if !issues.is_empty() {
        return Err(ProjectError {
            code: "PACKAGE_INVALID",
            message: "generated package manifest failed validation".into(),
            issues,
        });
    }
    let archive = build_archive(&manifest, &payload)?;
    if let Some(parent) = dest_file.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                ProjectError::new("IO_ERROR", format!("creating {}: {e}", parent.display()))
            })?;
        }
    }
    atomic_write_bytes(dest_file, &archive)?;
    Ok(PackageExportReport {
        archive_path: dest_file.display().to_string(),
        archive_sha256: sha256_hex(&archive),
        archive_size: archive.len() as u64,
        manifest,
    })
}

/// Read and fully verify a package archive without extracting it to
/// disk or executing anything in it.
fn read_package(archive_path: &Path) -> Result<PackageData, ProjectError> {
    let metadata = fs::metadata(archive_path).map_err(|e| {
        ProjectError::new(
            "PACKAGE_NOT_FOUND",
            format!("cannot read package {}: {e}", archive_path.display()),
        )
    })?;
    if !metadata.is_file() {
        return Err(ProjectError::new(
            "PACKAGE_NOT_FOUND",
            format!("{} is not a file", archive_path.display()),
        ));
    }
    if metadata.len() > MAX_ARCHIVE_BYTES {
        return Err(ProjectError::new(
            "PACKAGE_TOO_LARGE",
            format!("archive exceeds the {MAX_ARCHIVE_BYTES} byte limit"),
        ));
    }
    let archive_bytes = fs::read(archive_path).map_err(|e| {
        ProjectError::new(
            "IO_ERROR",
            format!("reading {}: {e}", archive_path.display()),
        )
    })?;
    let archive_sha256 = sha256_hex(&archive_bytes);

    let decoder = flate2::read::GzDecoder::new(&archive_bytes[..]);
    let mut archive = tar::Archive::new(decoder);
    let entries = archive
        .entries()
        .map_err(|e| unsafe_archive(format!("not a readable tar.gz archive: {e}")))?;

    let mut manifest_text: Option<String> = None;
    let mut payload: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut total: u64 = 0;
    let mut count = 0usize;
    for entry in entries {
        let mut entry = entry.map_err(|e| unsafe_archive(format!("corrupt archive entry: {e}")))?;
        count += 1;
        if count > MAX_ENTRIES + 1 {
            return Err(unsafe_archive(format!(
                "archive has more than {MAX_ENTRIES} entries"
            )));
        }
        let raw_path = String::from_utf8(entry.header().path_bytes().into_owned())
            .map_err(|_| unsafe_archive("archive entry path is not valid UTF-8"))?;
        let path = normalize_entry_path(&raw_path)?;
        let entry_type = entry.header().entry_type();
        if entry_type.is_dir() {
            continue;
        }
        if !entry_type.is_file() {
            return Err(unsafe_archive(format!(
                "archive entry {path:?} is not a regular file (symlinks, links and devices are refused)"
            )));
        }
        let size = entry.header().size().unwrap_or(0);
        if size > MAX_FILE_BYTES {
            return Err(unsafe_archive(format!(
                "archive entry {path:?} exceeds the {MAX_FILE_BYTES} byte per-file limit"
            )));
        }
        total += size;
        if total > MAX_TOTAL_BYTES {
            return Err(unsafe_archive(format!(
                "archive payload exceeds the {MAX_TOTAL_BYTES} byte limit"
            )));
        }
        let mut bytes = Vec::new();
        entry
            .by_ref()
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| unsafe_archive(format!("reading entry {path:?}: {e}")))?;
        if bytes.len() as u64 != size {
            return Err(unsafe_archive(format!(
                "archive entry {path:?} size does not match its header"
            )));
        }
        if path == PACKAGE_MANIFEST_FILE {
            if manifest_text.is_some() {
                return Err(unsafe_archive("archive has duplicate package manifests"));
            }
            manifest_text = Some(
                String::from_utf8(bytes)
                    .map_err(|_| unsafe_archive("package manifest is not valid UTF-8"))?,
            );
        } else if let Some(relative) = path.strip_prefix(PAYLOAD_PREFIX) {
            if !is_safe_relative_path(relative) {
                return Err(unsafe_archive(format!(
                    "payload path {relative:?} is not a safe relative path"
                )));
            }
            if payload.insert(relative.to_string(), bytes).is_some() {
                return Err(unsafe_archive(format!(
                    "archive has duplicate payload path {relative:?}"
                )));
            }
        } else {
            return Err(unsafe_archive(format!(
                "archive entry {path:?} is outside the package layout (expected {PACKAGE_MANIFEST_FILE} and {PAYLOAD_PREFIX}…)"
            )));
        }
    }

    let manifest_text = manifest_text.ok_or_else(|| {
        ProjectError::new(
            "PACKAGE_MANIFEST_MISSING",
            format!("archive has no {PACKAGE_MANIFEST_FILE}"),
        )
    })?;
    let manifest = PackageManifest::from_json(&manifest_text).map_err(|e| ProjectError {
        code: "PACKAGE_INVALID",
        message: "package manifest is invalid".into(),
        issues: vec![e],
    })?;
    let issues = manifest.validate();
    if !issues.is_empty() {
        return Err(ProjectError {
            code: "PACKAGE_INVALID",
            message: "package manifest failed validation".into(),
            issues,
        });
    }

    // Payload must match the manifest exactly: same paths, sizes, hashes.
    if payload.len() != manifest.files.len() {
        return Err(ProjectError::new(
            "PACKAGE_MANIFEST_MISMATCH",
            format!(
                "manifest lists {} files but the archive contains {} payload files",
                manifest.files.len(),
                payload.len()
            ),
        ));
    }
    for file in &manifest.files {
        let bytes = payload.get(&file.path).ok_or_else(|| {
            ProjectError::new(
                "PACKAGE_MANIFEST_MISMATCH",
                format!("manifest file {:?} is missing from the archive", file.path),
            )
        })?;
        if bytes.len() as u64 != file.size || sha256_hex(bytes) != file.sha256 {
            return Err(ProjectError::new(
                "PACKAGE_CHECKSUM_MISMATCH",
                format!("checksum mismatch for {:?}", file.path),
            ));
        }
    }

    let mut warnings = Vec::new();
    if manifest.signature.is_some() {
        warnings.push(
            "package carries signature metadata, but this version does not verify signatures; \
             treat the publisher as unverified"
                .into(),
        );
    }
    if !manifest.permissions.is_empty() {
        warnings.push(format!(
            "package declares permissions: {}",
            manifest.permissions.join(", ")
        ));
    }
    let inspect = PackageInspect {
        archive_path: archive_path.display().to_string(),
        archive_sha256,
        archive_size: archive_bytes.len() as u64,
        file_count: manifest.files.len(),
        total_size: manifest.files.iter().map(|f| f.size).sum(),
        manifest,
        warnings,
    };
    Ok(PackageData { inspect, payload })
}

fn normalize_entry_path(raw: &str) -> Result<String, ProjectError> {
    if raw.contains('\\') {
        return Err(unsafe_archive(format!(
            "archive entry path {raw:?} contains backslashes"
        )));
    }
    let mut path = raw;
    while let Some(stripped) = path.strip_prefix("./") {
        path = stripped;
    }
    let path = path.trim_end_matches('/');
    if path.is_empty() || !is_safe_relative_path(path) {
        return Err(unsafe_archive(format!(
            "archive entry path {raw:?} is absolute or contains traversal"
        )));
    }
    Ok(path.to_string())
}

/// Inspect a package: manifest, file list, checksum verification and
/// warnings. Extracts nothing, executes nothing.
pub fn inspect_package(archive_path: &Path) -> Result<PackageInspect, ProjectError> {
    Ok(read_package(archive_path)?.inspect)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallFilePlan {
    pub path: String,
    /// `create`, `replace` or `unchanged`.
    pub action: String,
    pub sha256: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub existing_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallPlan {
    pub archive_path: String,
    pub archive_sha256: String,
    pub install_root: String,
    pub install_dir: String,
    pub manifest: PackageManifest,
    pub files: Vec<InstallFilePlan>,
    pub needs_overwrite_approval: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallReport {
    pub install_dir: String,
    pub written: Vec<String>,
    pub unchanged: Vec<String>,
    pub record_path: String,
}

fn install_dir_for(root: &Path, id: &str, version: &str) -> PathBuf {
    root.join(id).join(version)
}

fn current_hash(path: &Path) -> Result<Option<String>, ProjectError> {
    if path.is_file() {
        if fs::symlink_metadata(path)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err(ProjectError::new(
                "PACKAGE_DEST_INVALID",
                format!(
                    "{} is a symlink; refusing to write through it",
                    path.display()
                ),
            ));
        }
        let bytes = fs::read(path).map_err(|e| {
            ProjectError::new("IO_ERROR", format!("reading {}: {e}", path.display()))
        })?;
        Ok(Some(sha256_hex(&bytes)))
    } else if path.exists() || path.symlink_metadata().is_ok() {
        Err(ProjectError::new(
            "PACKAGE_DEST_INVALID",
            format!("{} exists and is not a regular file", path.display()),
        ))
    } else {
        Ok(None)
    }
}

/// Plan installing `archive_path` under `install_root`
/// (`<root>/<id>/<version>`). Planning writes nothing.
pub fn plan_install(archive_path: &Path, install_root: &Path) -> Result<InstallPlan, ProjectError> {
    let data = read_package(archive_path)?;
    let manifest = data.inspect.manifest.clone();
    let install_dir = install_dir_for(install_root, &manifest.id, &manifest.version);
    let mut files = Vec::new();
    for file in &manifest.files {
        if install_dir.is_dir() {
            resolve_inside(&install_dir, &file.path)?;
        }
        let existing = current_hash(&install_dir.join(&file.path))?;
        let action = match &existing {
            None => "create",
            Some(hash) if *hash == file.sha256 => "unchanged",
            Some(_) => "replace",
        };
        files.push(InstallFilePlan {
            path: file.path.clone(),
            action: action.into(),
            sha256: file.sha256.clone(),
            size: file.size,
            existing_sha256: existing,
        });
    }
    let needs_overwrite_approval = files.iter().any(|f| f.action == "replace");
    let mut warnings = data.inspect.warnings.clone();
    if needs_overwrite_approval {
        warnings.push(
            "existing installed files would be replaced; explicit approval is required".into(),
        );
    }
    Ok(InstallPlan {
        archive_path: archive_path.display().to_string(),
        archive_sha256: data.inspect.archive_sha256,
        install_root: install_root.display().to_string(),
        install_dir: install_dir.display().to_string(),
        manifest,
        files,
        needs_overwrite_approval,
        warnings,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallRecord {
    format: String,
    package_id: String,
    version: String,
    archive_sha256: String,
    manifest: PackageManifest,
    files: Vec<PackageFileEntry>,
}

/// Apply an install plan after explicit approval. Re-reads and
/// re-verifies the archive and the destination state; a changed
/// archive or destination makes the plan stale and is refused.
pub fn apply_install(
    plan: &InstallPlan,
    approve_overwrite: bool,
) -> Result<InstallReport, ProjectError> {
    let data = read_package(Path::new(&plan.archive_path))?;
    if data.inspect.archive_sha256 != plan.archive_sha256 || data.inspect.manifest != plan.manifest
    {
        return Err(ProjectError::new(
            "PACKAGE_PLAN_STALE",
            "the archive changed since the install plan was made; plan again",
        ));
    }
    let install_dir = PathBuf::from(&plan.install_dir);
    for file in &plan.files {
        let current = current_hash(&install_dir.join(&file.path))?;
        if current != file.existing_sha256 {
            return Err(ProjectError::new(
                "PACKAGE_PLAN_STALE",
                format!(
                    "{} changed since the install plan was made; plan again",
                    file.path
                ),
            ));
        }
    }
    if plan.needs_overwrite_approval && !approve_overwrite {
        return Err(ProjectError::new(
            "PACKAGE_OVERWRITE_NOT_APPROVED",
            "existing installed files would be replaced; explicit approval is required",
        ));
    }

    fs::create_dir_all(&install_dir).map_err(|e| {
        ProjectError::new(
            "IO_ERROR",
            format!("creating {}: {e}", install_dir.display()),
        )
    })?;
    let mut written = Vec::new();
    let mut unchanged = Vec::new();
    for file in &plan.files {
        if file.action == "unchanged" {
            unchanged.push(file.path.clone());
            continue;
        }
        let bytes = data.payload.get(&file.path).ok_or_else(|| {
            ProjectError::new(
                "PACKAGE_PLAN_STALE",
                format!("payload file {:?} vanished from the archive", file.path),
            )
        })?;
        let dest = resolve_inside(&install_dir, &file.path)?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                ProjectError::new("IO_ERROR", format!("creating {}: {e}", parent.display()))
            })?;
        }
        let dest = resolve_inside(&install_dir, &file.path)?;
        atomic_write_bytes(&dest, bytes)?;
        written.push(file.path.clone());
    }
    // Record last: a record on disk means a complete install, and it
    // is the exact list uninstall is allowed to delete.
    let record = InstallRecord {
        format: "scarlix.install-record".into(),
        package_id: plan.manifest.id.clone(),
        version: plan.manifest.version.clone(),
        archive_sha256: plan.archive_sha256.clone(),
        manifest: plan.manifest.clone(),
        files: plan.manifest.files.clone(),
    };
    let mut record_json = serde_json::to_string_pretty(&record)
        .map_err(|e| ProjectError::new("PACKAGE_INVALID", format!("install record: {e}")))?;
    record_json.push('\n');
    let record_path = install_dir.join(INSTALL_RECORD_FILE);
    atomic_write_bytes(&record_path, record_json.as_bytes())?;
    Ok(InstallReport {
        install_dir: plan.install_dir.clone(),
        written,
        unchanged,
        record_path: record_path.display().to_string(),
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallFilePlan {
    pub path: String,
    /// `delete`, `missing` or `modified`.
    pub action: String,
    pub recorded_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallPlan {
    pub install_root: String,
    pub install_dir: String,
    pub package_id: String,
    pub version: String,
    pub files: Vec<UninstallFilePlan>,
    pub needs_modified_approval: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallReport {
    pub install_dir: String,
    pub deleted: Vec<String>,
    pub missing: Vec<String>,
    pub warnings: Vec<String>,
}

fn read_install_record(install_dir: &Path) -> Result<InstallRecord, ProjectError> {
    let record_path = install_dir.join(INSTALL_RECORD_FILE);
    let text = fs::read_to_string(&record_path).map_err(|_| {
        ProjectError::new(
            "PACKAGE_NOT_INSTALLED",
            format!(
                "no install record in {}; nothing was installed there by Studio",
                install_dir.display()
            ),
        )
    })?;
    serde_json::from_str(&text).map_err(|e| {
        ProjectError::new(
            "PACKAGE_INVALID",
            format!("install record is not valid JSON ({e})"),
        )
    })
}

/// Plan uninstalling `<root>/<id>/<version>`: only files in the
/// install record are ever deleted; files modified since install are
/// flagged and need separate approval.
pub fn plan_uninstall(
    install_root: &Path,
    package_id: &str,
    version: &str,
) -> Result<UninstallPlan, ProjectError> {
    if !is_reverse_id(package_id) || !is_semver(version) {
        return Err(ProjectError::new(
            "PACKAGE_INVALID",
            "package id must be a reverse-domain id and version must be semver",
        ));
    }
    let install_dir = install_dir_for(install_root, package_id, version);
    let record = read_install_record(&install_dir)?;
    if record.package_id != package_id || record.version != version {
        return Err(ProjectError::new(
            "PACKAGE_INVALID",
            "install record does not match the requested package",
        ));
    }
    let mut files = Vec::new();
    for file in &record.files {
        if !is_safe_relative_path(&file.path) {
            return Err(ProjectError::new(
                "PACKAGE_INVALID",
                format!("install record path {:?} is unsafe", file.path),
            ));
        }
        let current = current_hash(&install_dir.join(&file.path))?;
        let action = match &current {
            None => "missing",
            Some(hash) if *hash == file.sha256 => "delete",
            Some(_) => "modified",
        };
        files.push(UninstallFilePlan {
            path: file.path.clone(),
            action: action.into(),
            recorded_sha256: file.sha256.clone(),
            current_sha256: current,
        });
    }
    let needs_modified_approval = files.iter().any(|f| f.action == "modified");
    let mut warnings = Vec::new();
    if needs_modified_approval {
        warnings.push(
            "some installed files were modified since install; deleting them needs explicit approval"
                .into(),
        );
    }
    Ok(UninstallPlan {
        install_root: install_root.display().to_string(),
        install_dir: install_dir.display().to_string(),
        package_id: package_id.to_string(),
        version: version.to_string(),
        files,
        needs_modified_approval,
        warnings,
    })
}

/// Apply an uninstall plan. Re-plans and refuses if anything changed
/// since planning; deletes only recorded files plus the record, and
/// removes directories only when they become empty.
pub fn apply_uninstall(
    plan: &UninstallPlan,
    approve_modified: bool,
) -> Result<UninstallReport, ProjectError> {
    let fresh = plan_uninstall(
        Path::new(&plan.install_root),
        &plan.package_id,
        &plan.version,
    )?;
    if fresh.files != plan.files || fresh.install_dir != plan.install_dir {
        return Err(ProjectError::new(
            "PACKAGE_PLAN_STALE",
            "installed files changed since the uninstall plan was made; plan again",
        ));
    }
    if plan.needs_modified_approval && !approve_modified {
        return Err(ProjectError::new(
            "PACKAGE_UNINSTALL_MODIFIED_NOT_APPROVED",
            "modified installed files would be deleted; explicit approval is required",
        ));
    }
    let install_dir = PathBuf::from(&plan.install_dir);
    let mut deleted = Vec::new();
    let mut missing = Vec::new();
    let mut parents: Vec<PathBuf> = Vec::new();
    for file in &plan.files {
        if file.action == "missing" {
            missing.push(file.path.clone());
            continue;
        }
        let dest = resolve_inside(&install_dir, &file.path)?;
        fs::remove_file(&dest).map_err(|e| {
            ProjectError::new("IO_ERROR", format!("deleting {}: {e}", dest.display()))
        })?;
        if let Some(parent) = dest.parent() {
            parents.push(parent.to_path_buf());
        }
        deleted.push(file.path.clone());
    }
    let record_path = install_dir.join(INSTALL_RECORD_FILE);
    if record_path.is_file() {
        fs::remove_file(&record_path).map_err(|e| {
            ProjectError::new(
                "IO_ERROR",
                format!("deleting {}: {e}", record_path.display()),
            )
        })?;
    }
    // Remove now-empty directories bottom-up, stopping at the root.
    parents.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    parents.dedup();
    for parent in parents {
        let mut dir = parent.as_path();
        while dir != install_dir && dir.starts_with(&install_dir) {
            if fs::remove_dir(dir).is_err() {
                break;
            }
            match dir.parent() {
                Some(next) => dir = next,
                None => break,
            }
        }
    }
    let mut warnings = Vec::new();
    if fs::remove_dir(&install_dir).is_err() {
        warnings.push(
            "install directory still contains files that were not installed by Studio; they were left untouched"
                .into(),
        );
    } else if let Some(id_dir) = install_dir.parent() {
        let _ = fs::remove_dir(id_dir);
    }
    Ok(UninstallReport {
        install_dir: plan.install_dir.clone(),
        deleted,
        missing,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{ProjectMeta, ProjectType};
    use crate::storage::create_project;
    use crate::theme::ThemeTokens;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "scarlix-package-test-{label}-{}-{}",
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

    fn make_project(dir: &Path) {
        let meta = ProjectMeta {
            id: "org.example.midnight-theme".into(),
            name: "Midnight".into(),
            description: Some("A dark theme".into()),
            version: "1.0.0".into(),
            project_type: ProjectType::Theme,
            license: Some("MIT".into()),
            authors: vec![crate::project::Author {
                name: "Example Author".into(),
                url: None,
            }],
        };
        let tokens = ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap();
        create_project(dir, meta, tokens).unwrap();
    }

    fn export_sample(tmp: &TempDir) -> PathBuf {
        let project = tmp.path().join("project");
        make_project(&project);
        let archive = tmp.path().join("midnight.scarlix-pkg.tar.gz");
        export_project_package(&project, &archive, &[], false).unwrap();
        archive
    }

    #[test]
    fn export_is_deterministic_and_inspectable() {
        let tmp = TempDir::new("deterministic");
        let project = tmp.path().join("project");
        make_project(&project);
        let a = tmp.path().join("a.tar.gz");
        let b = tmp.path().join("b.tar.gz");
        let report_a = export_project_package(&project, &a, &[], false).unwrap();
        let report_b = export_project_package(&project, &b, &[], false).unwrap();
        assert_eq!(report_a.archive_sha256, report_b.archive_sha256);
        assert_eq!(fs::read(&a).unwrap(), fs::read(&b).unwrap());
        assert_eq!(report_a.manifest.id, "org.example.midnight-theme");
        assert_eq!(report_a.manifest.files.len(), 2);

        // Overwriting an existing archive needs approval.
        let err = export_project_package(&project, &a, &[], false).unwrap_err();
        assert_eq!(err.code, "PACKAGE_EXPORT_EXISTS");

        let inspect = inspect_package(&a).unwrap();
        assert_eq!(inspect.file_count, 2);
        assert_eq!(inspect.manifest.license, "MIT");
        assert!(inspect.warnings.is_empty());
    }

    #[test]
    fn install_and_uninstall_round_trip() {
        let tmp = TempDir::new("roundtrip");
        let archive = export_sample(&tmp);
        let root = tmp.path().join("packages");

        let plan = plan_install(&archive, &root).unwrap();
        assert!(!plan.needs_overwrite_approval);
        assert!(plan.files.iter().all(|f| f.action == "create"));
        // Planning writes nothing.
        assert!(!root.exists());

        let report = apply_install(&plan, false).unwrap();
        let install_dir = PathBuf::from(&report.install_dir);
        assert!(install_dir.join("project.sudp.json").is_file());
        assert!(install_dir.join("theme/tokens.json").is_file());
        assert!(install_dir.join(INSTALL_RECORD_FILE).is_file());

        // Re-install of the same package is unchanged, no approval needed.
        let plan2 = plan_install(&archive, &root).unwrap();
        assert!(plan2.files.iter().all(|f| f.action == "unchanged"));
        assert!(apply_install(&plan2, false).unwrap().written.is_empty());

        // An unrecorded file in the install dir survives uninstall.
        fs::write(install_dir.join("user-note.txt"), "keep me").unwrap();
        let uninstall = plan_uninstall(&root, "org.example.midnight-theme", "1.0.0").unwrap();
        assert!(!uninstall.needs_modified_approval);
        let report = apply_uninstall(&uninstall, false).unwrap();
        assert_eq!(report.deleted.len(), 2);
        assert!(!install_dir.join("project.sudp.json").exists());
        assert_eq!(
            fs::read_to_string(install_dir.join("user-note.txt")).unwrap(),
            "keep me"
        );
        assert!(!report.warnings.is_empty());
    }

    #[test]
    fn install_replace_and_modified_uninstall_need_approval() {
        let tmp = TempDir::new("approval");
        let archive = export_sample(&tmp);
        let root = tmp.path().join("packages");
        apply_install(&plan_install(&archive, &root).unwrap(), false).unwrap();
        let install_dir = root.join("org.example.midnight-theme").join("1.0.0");

        // Tamper with an installed file: reinstall would replace it,
        // uninstall would delete a modified file. Both need approval.
        fs::write(install_dir.join("theme/tokens.json"), "{}").unwrap();
        let plan = plan_install(&archive, &root).unwrap();
        assert!(plan.needs_overwrite_approval);
        assert_eq!(
            apply_install(&plan, false).unwrap_err().code,
            "PACKAGE_OVERWRITE_NOT_APPROVED"
        );
        apply_install(&plan, true).unwrap();

        fs::write(install_dir.join("theme/tokens.json"), "{}").unwrap();
        let uninstall = plan_uninstall(&root, "org.example.midnight-theme", "1.0.0").unwrap();
        assert!(uninstall.needs_modified_approval);
        assert_eq!(
            apply_uninstall(&uninstall, false).unwrap_err().code,
            "PACKAGE_UNINSTALL_MODIFIED_NOT_APPROVED"
        );
        apply_uninstall(&uninstall, true).unwrap();
        assert!(!install_dir.exists());
    }

    fn raw_archive(
        tmp: &TempDir,
        name: &str,
        entries: &[(&str, tar::EntryType, &[u8])],
    ) -> PathBuf {
        let encoder = flate2::GzBuilder::new()
            .mtime(0)
            .write(Vec::new(), flate2::Compression::default());
        let mut builder = tar::Builder::new(encoder);
        for (path, entry_type, bytes) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_mtime(0);
            header.set_entry_type(*entry_type);
            if *entry_type == tar::EntryType::Symlink {
                header.set_link_name("/etc/passwd").unwrap();
            }
            // append_data may refuse traversal paths itself; write the
            // header manually for hostile fixtures.
            header.set_path(path).unwrap_or(());
            header.set_cksum();
            builder.append(&header, *bytes).unwrap();
        }
        let bytes = builder.into_inner().unwrap().finish().unwrap();
        let archive = tmp.path().join(name);
        fs::write(&archive, bytes).unwrap();
        archive
    }

    fn manifest_json(files: &[(&str, &[u8])]) -> String {
        let manifest = PackageManifest {
            manifest_version: PACKAGE_MANIFEST_VERSION.into(),
            format: PACKAGE_FORMAT.into(),
            id: "org.example.evil".into(),
            name: "Evil".into(),
            version: "1.0.0".into(),
            description: None,
            license: "MIT".into(),
            author: "Evil".into(),
            publisher: None,
            sudp_compatibility: "1.0.0".into(),
            sdk_compatibility: SDK_COMPATIBILITY.into(),
            targets: Vec::new(),
            permissions: Vec::new(),
            files: files
                .iter()
                .map(|(path, bytes)| PackageFileEntry {
                    path: path.to_string(),
                    sha256: sha256_hex(bytes),
                    size: bytes.len() as u64,
                })
                .collect(),
            signature: None,
        };
        serde_json::to_string_pretty(&manifest).unwrap()
    }

    #[test]
    fn malicious_archives_are_refused() {
        let tmp = TempDir::new("malicious");
        let payload: &[u8] = b"{}";
        let manifest = manifest_json(&[("project.sudp.json", payload)]);

        // Path traversal entry.
        let archive = raw_archive(
            &tmp,
            "traversal.tar.gz",
            &[
                (
                    PACKAGE_MANIFEST_FILE,
                    tar::EntryType::Regular,
                    manifest.as_bytes(),
                ),
                ("project/../../escape.txt", tar::EntryType::Regular, payload),
            ],
        );
        assert_eq!(
            inspect_package(&archive).unwrap_err().code,
            "PACKAGE_ARCHIVE_UNSAFE"
        );

        // Absolute path entry.
        let archive = raw_archive(
            &tmp,
            "absolute.tar.gz",
            &[
                (
                    PACKAGE_MANIFEST_FILE,
                    tar::EntryType::Regular,
                    manifest.as_bytes(),
                ),
                ("/tmp/escape.txt", tar::EntryType::Regular, payload),
            ],
        );
        assert_eq!(
            inspect_package(&archive).unwrap_err().code,
            "PACKAGE_ARCHIVE_UNSAFE"
        );

        // Symlink entry.
        let archive = raw_archive(
            &tmp,
            "symlink.tar.gz",
            &[
                (
                    PACKAGE_MANIFEST_FILE,
                    tar::EntryType::Regular,
                    manifest.as_bytes(),
                ),
                ("project/link", tar::EntryType::Symlink, b""),
            ],
        );
        assert_eq!(
            inspect_package(&archive).unwrap_err().code,
            "PACKAGE_ARCHIVE_UNSAFE"
        );

        // Missing manifest.
        let archive = raw_archive(
            &tmp,
            "nomanifest.tar.gz",
            &[(
                "project/project.sudp.json",
                tar::EntryType::Regular,
                payload,
            )],
        );
        assert_eq!(
            inspect_package(&archive).unwrap_err().code,
            "PACKAGE_MANIFEST_MISSING"
        );

        // Checksum mismatch: manifest describes different bytes.
        let lying_manifest = manifest_json(&[("project.sudp.json", b"different")]);
        let archive = raw_archive(
            &tmp,
            "checksum.tar.gz",
            &[
                (
                    PACKAGE_MANIFEST_FILE,
                    tar::EntryType::Regular,
                    lying_manifest.as_bytes(),
                ),
                (
                    "project/project.sudp.json",
                    tar::EntryType::Regular,
                    payload,
                ),
            ],
        );
        assert_eq!(
            inspect_package(&archive).unwrap_err().code,
            "PACKAGE_CHECKSUM_MISMATCH"
        );
    }

    #[test]
    fn signature_metadata_is_reported_unverified() {
        let tmp = TempDir::new("signature");
        let payload: &[u8] = b"{}";
        let mut manifest: PackageManifest =
            serde_json::from_str(&manifest_json(&[("project.sudp.json", payload)])).unwrap();
        manifest.signature = Some(SignatureMetadata {
            algorithm: "ed25519".into(),
            signer: "someone".into(),
            value: "AAAA".into(),
        });
        let manifest_text = serde_json::to_string_pretty(&manifest).unwrap();
        let archive = raw_archive(
            &tmp,
            "signed.tar.gz",
            &[
                (
                    PACKAGE_MANIFEST_FILE,
                    tar::EntryType::Regular,
                    manifest_text.as_bytes(),
                ),
                (
                    "project/project.sudp.json",
                    tar::EntryType::Regular,
                    payload,
                ),
            ],
        );
        let inspect = inspect_package(&archive).unwrap();
        assert!(inspect
            .warnings
            .iter()
            .any(|w| w.contains("does not verify signatures")));
    }

    #[test]
    fn uninstall_not_installed_is_structured_error() {
        let tmp = TempDir::new("notinstalled");
        let err = plan_uninstall(tmp.path(), "org.example.nope", "1.0.0").unwrap_err();
        assert_eq!(err.code, "PACKAGE_NOT_INSTALLED");
    }
}
