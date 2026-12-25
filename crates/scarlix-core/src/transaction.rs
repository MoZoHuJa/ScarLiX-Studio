//! Transactional apply layer (Milestone G, ADR-006).
//!
//! Every ADR-004 apply that writes into a user-chosen destination
//! directory now runs as a transaction:
//!
//! 1. **Backup** — before the first write, every file that would be
//!    replaced or deleted is copied into
//!    `<dest>/.scarlix-backups/<tx-id>/files/<relative path>` and a
//!    `transaction.json` manifest records, per path, whether it
//!    existed, its hash before and its expected hash after
//!    (`null` after = the transaction deletes it).
//! 2. **Atomic writes** — unchanged from ADR-004 (temp + rename,
//!    confined to the destination, symlink escapes refused).
//! 3. **Rollback** — if any write fails mid-apply, already-written
//!    files are restored from the backup and newly created files are
//!    removed, so the destination returns to its pre-apply state.
//! 4. **Undo** — [`undo_last_transaction`] reverses the most recent
//!    committed transaction, but only while every touched file still
//!    matches its recorded after-hash; a file changed since apply
//!    makes undo refuse (`TX_UNDO_CONFLICT`) instead of silently
//!    discarding the user's newer edit.
//! 5. **Managed-path manifest + doctor** — each committed apply
//!    updates `<dest>/.scarlix-managed.json` with the paths Studio
//!    manages and their hashes. [`doctor`] compares that manifest
//!    with the disk and reports `ok` / `missing` / `modified` per
//!    managed path, plus `unmanaged` for files Studio did not write
//!    (informational, never deleted).
//!
//! Backup and manifest directories live inside the destination so a
//! transaction is self-contained and survives restarts. They are
//! Studio bookkeeping, clearly named, and doctor reports them as
//! managed infrastructure rather than user content. Nothing here
//! ever writes outside the destination directory.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::storage::{atomic_write_bytes, resolve_inside, ProjectError};
use crate::validate::is_safe_relative_path;

pub const BACKUP_DIR: &str = ".scarlix-backups";
pub const MANAGED_MANIFEST_FILE: &str = ".scarlix-managed.json";
const TRANSACTION_FILE: &str = "transaction.json";
const TRANSACTION_FORMAT: &str = "scarlix.apply-transaction";
const MANAGED_FORMAT: &str = "scarlix.managed-paths";
const FORMAT_VERSION: &str = "1.0.0";

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// One path a transaction touches. `after_hash: None` means the
/// transaction deletes the file (package uninstall).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionEntry {
    pub path: String,
    pub existed_before: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_hash: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TransactionManifest {
    format: String,
    format_version: String,
    id: String,
    /// What produced the transaction, e.g. `export:scarlix.noctalia`,
    /// `package-install`, `package-uninstall`.
    kind: String,
    entries: Vec<TransactionEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManagedManifest {
    format: String,
    format_version: String,
    /// Managed path -> sha256 of the content Studio last wrote.
    files: std::collections::BTreeMap<String, String>,
    last_transaction_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoReport {
    pub dest_dir: String,
    pub transaction_id: String,
    /// Paths restored from backup.
    pub restored: Vec<String>,
    /// Paths removed because the transaction had created them.
    pub removed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorFinding {
    pub path: String,
    /// `ok`, `missing`, `modified`, `unmanaged` or `no-manifest`.
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReport {
    pub dest_dir: String,
    /// True when every managed path is present and unmodified.
    /// Unmanaged files do not affect health.
    pub healthy: bool,
    pub findings: Vec<DoctorFinding>,
    pub last_transaction_id: Option<String>,
}

fn io(context: &str, e: &std::io::Error) -> ProjectError {
    ProjectError::new("IO_ERROR", format!("{context}: {e}"))
}

fn current_file_hash(path: &Path) -> Result<Option<String>, ProjectError> {
    if path.is_file() {
        if fs::symlink_metadata(path)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err(ProjectError::new(
                "TX_DEST_INVALID",
                format!("{} is a symlink; refusing to touch it", path.display()),
            ));
        }
        let bytes = fs::read(path).map_err(|e| io(&format!("reading {}", path.display()), &e))?;
        Ok(Some(sha256_hex(&bytes)))
    } else if path.exists() || path.symlink_metadata().is_ok() {
        Err(ProjectError::new(
            "TX_DEST_INVALID",
            format!("{} exists and is not a regular file", path.display()),
        ))
    } else {
        Ok(None)
    }
}

fn list_transaction_ids(dest_dir: &Path) -> Vec<String> {
    let backup_root = dest_dir.join(BACKUP_DIR);
    let mut ids: Vec<String> = fs::read_dir(&backup_root)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|name| name.starts_with("tx-"))
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids
}

fn next_transaction_id(dest_dir: &Path) -> String {
    let max = list_transaction_ids(dest_dir)
        .iter()
        .filter_map(|id| id.strip_prefix("tx-").and_then(|n| n.parse::<u64>().ok()))
        .max()
        .unwrap_or(0);
    format!("tx-{:04}", max + 1)
}

/// A begun transaction: backups are on disk, writes may proceed.
/// Call [`Transaction::commit`] after successful writes or
/// [`Transaction::rollback`] on failure. Dropping without either
/// leaves the backup in place for manual recovery/undo.
#[derive(Debug)]
pub struct Transaction {
    dest_dir: PathBuf,
    pub id: String,
    pub backup_dir: PathBuf,
    manifest: TransactionManifest,
}

impl Transaction {
    /// Back up every entry that exists before the apply and record
    /// the transaction manifest. `entries` carry the expected
    /// before/after hashes from the plan; the actual before-state is
    /// re-checked here so a stale plan cannot start a transaction.
    pub fn begin(
        dest_dir: &Path,
        kind: &str,
        entries: Vec<TransactionEntry>,
    ) -> Result<Self, ProjectError> {
        fs::create_dir_all(dest_dir)
            .map_err(|e| io(&format!("creating {}", dest_dir.display()), &e))?;
        for entry in &entries {
            if !is_safe_relative_path(&entry.path) {
                return Err(ProjectError::new(
                    "TX_PLAN_INVALID",
                    format!("unsafe transaction path {:?}", entry.path),
                ));
            }
            let current = current_file_hash(&dest_dir.join(&entry.path))?;
            if current != entry.before_hash || current.is_some() != entry.existed_before {
                return Err(ProjectError::new(
                    "TX_PLAN_STALE",
                    format!("{} changed since the plan was made; plan again", entry.path),
                ));
            }
        }
        let id = next_transaction_id(dest_dir);
        let backup_dir = dest_dir.join(BACKUP_DIR).join(&id);
        let files_dir = backup_dir.join("files");
        fs::create_dir_all(&files_dir)
            .map_err(|e| io(&format!("creating {}", files_dir.display()), &e))?;
        for entry in &entries {
            if entry.existed_before {
                let source = resolve_inside(dest_dir, &entry.path)?;
                let bytes = fs::read(&source)
                    .map_err(|e| io(&format!("backing up {}", source.display()), &e))?;
                if Some(sha256_hex(&bytes)) != entry.before_hash {
                    return Err(ProjectError::new(
                        "TX_PLAN_STALE",
                        format!("{} changed while backing up; plan again", entry.path),
                    ));
                }
                let backup_path = files_dir.join(&entry.path);
                if let Some(parent) = backup_path.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| io(&format!("creating {}", parent.display()), &e))?;
                }
                atomic_write_bytes(&backup_path, &bytes)?;
            }
        }
        let manifest = TransactionManifest {
            format: TRANSACTION_FORMAT.into(),
            format_version: FORMAT_VERSION.into(),
            id: id.clone(),
            kind: kind.to_string(),
            entries,
        };
        let mut text = serde_json::to_string_pretty(&manifest)
            .map_err(|e| ProjectError::new("TX_INVALID", format!("transaction manifest: {e}")))?;
        text.push('\n');
        atomic_write_bytes(&backup_dir.join(TRANSACTION_FILE), text.as_bytes())?;
        Ok(Self {
            dest_dir: dest_dir.to_path_buf(),
            id,
            backup_dir,
            manifest,
        })
    }

    /// Mark the transaction committed: update the managed-path
    /// manifest so doctor knows what Studio owns and at which hash.
    pub fn commit(&self) -> Result<(), ProjectError> {
        let mut managed = read_managed_manifest(&self.dest_dir).unwrap_or(ManagedManifest {
            format: MANAGED_FORMAT.into(),
            format_version: FORMAT_VERSION.into(),
            files: Default::default(),
            last_transaction_id: None,
        });
        for entry in &self.manifest.entries {
            match &entry.after_hash {
                Some(hash) => {
                    managed.files.insert(entry.path.clone(), hash.clone());
                }
                None => {
                    managed.files.remove(&entry.path);
                }
            }
        }
        managed.last_transaction_id = Some(self.id.clone());
        write_managed_manifest(&self.dest_dir, &managed)
    }

    /// Restore the pre-transaction state after a failed apply.
    /// Best-effort per file; the first error is reported but the
    /// remaining files are still restored.
    pub fn rollback(&self) -> Result<(), ProjectError> {
        restore_entries(&self.dest_dir, &self.backup_dir, &self.manifest.entries).map(|_| ())
    }
}

/// Shared restore used by rollback and undo: files that existed are
/// copied back from backup, files the transaction created are
/// removed. Returns (restored, removed).
fn restore_entries(
    dest_dir: &Path,
    backup_dir: &Path,
    entries: &[TransactionEntry],
) -> Result<(Vec<String>, Vec<String>), ProjectError> {
    let mut restored = Vec::new();
    let mut removed = Vec::new();
    let mut first_error: Option<ProjectError> = None;
    for entry in entries {
        let result = (|| -> Result<bool, ProjectError> {
            let dest = resolve_inside(dest_dir, &entry.path)?;
            if entry.existed_before {
                let backup_path = backup_dir.join("files").join(&entry.path);
                let bytes = fs::read(&backup_path).map_err(|e| {
                    ProjectError::new(
                        "TX_BACKUP_MISSING",
                        format!("backup for {} is missing ({e})", entry.path),
                    )
                })?;
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| io(&format!("creating {}", parent.display()), &e))?;
                }
                let dest = resolve_inside(dest_dir, &entry.path)?;
                atomic_write_bytes(&dest, &bytes)?;
                Ok(true)
            } else {
                if dest.is_file() {
                    fs::remove_file(&dest)
                        .map_err(|e| io(&format!("removing {}", dest.display()), &e))?;
                }
                Ok(false)
            }
        })();
        match result {
            Ok(true) => restored.push(entry.path.clone()),
            Ok(false) => removed.push(entry.path.clone()),
            Err(e) => {
                if first_error.is_none() {
                    first_error = Some(e);
                }
            }
        }
    }
    match first_error {
        Some(e) => Err(e),
        None => Ok((restored, removed)),
    }
}

fn read_transaction(dest_dir: &Path, id: &str) -> Result<TransactionManifest, ProjectError> {
    let path = dest_dir.join(BACKUP_DIR).join(id).join(TRANSACTION_FILE);
    let text = fs::read_to_string(&path).map_err(|_| {
        ProjectError::new(
            "TX_NOT_FOUND",
            format!("no transaction {id} in {}", dest_dir.display()),
        )
    })?;
    serde_json::from_str(&text).map_err(|e| {
        ProjectError::new(
            "TX_INVALID",
            format!("transaction manifest {id} is not valid JSON ({e})"),
        )
    })
}

/// Undo the most recent committed transaction in `dest_dir`.
/// Refuses when any touched file no longer matches its recorded
/// after-hash, so a newer user edit is never silently discarded.
pub fn undo_last_transaction(dest_dir: &Path) -> Result<UndoReport, ProjectError> {
    let ids = list_transaction_ids(dest_dir);
    let id = ids.last().ok_or_else(|| {
        ProjectError::new(
            "TX_NOTHING_TO_UNDO",
            format!("no apply transaction recorded in {}", dest_dir.display()),
        )
    })?;
    let manifest = read_transaction(dest_dir, id)?;
    for entry in &manifest.entries {
        let current = current_file_hash(&dest_dir.join(&entry.path))?;
        if current != entry.after_hash {
            return Err(ProjectError::new(
                "TX_UNDO_CONFLICT",
                format!(
                    "{} changed since the apply; undo would discard that change, so it was refused",
                    entry.path
                ),
            ));
        }
    }
    let backup_dir = dest_dir.join(BACKUP_DIR).join(id);
    let (restored, removed) = restore_entries(dest_dir, &backup_dir, &manifest.entries)?;
    // Reflect the undo in the managed manifest.
    if let Some(mut managed) = read_managed_manifest(dest_dir) {
        for entry in &manifest.entries {
            match &entry.before_hash {
                Some(hash) => {
                    managed.files.insert(entry.path.clone(), hash.clone());
                }
                None => {
                    managed.files.remove(&entry.path);
                }
            }
        }
        managed.last_transaction_id = ids.iter().rev().nth(1).cloned();
        let _ = write_managed_manifest(dest_dir, &managed);
    }
    // The backup has served its purpose; remove it so the next undo
    // targets the previous transaction.
    let _ = fs::remove_dir_all(&backup_dir);
    Ok(UndoReport {
        dest_dir: dest_dir.display().to_string(),
        transaction_id: id.clone(),
        restored,
        removed,
    })
}

fn read_managed_manifest(dest_dir: &Path) -> Option<ManagedManifest> {
    let text = fs::read_to_string(dest_dir.join(MANAGED_MANIFEST_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_managed_manifest(dest_dir: &Path, managed: &ManagedManifest) -> Result<(), ProjectError> {
    let mut text = serde_json::to_string_pretty(managed)
        .map_err(|e| ProjectError::new("TX_INVALID", format!("managed manifest: {e}")))?;
    text.push('\n');
    atomic_write_bytes(&dest_dir.join(MANAGED_MANIFEST_FILE), text.as_bytes())
}

fn collect_files(dir: &Path, base: &Path, out: &mut Vec<String>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.is_dir() {
                collect_files(&path, base, out);
            } else if path.is_file() {
                if let Ok(relative) = path.strip_prefix(base) {
                    out.push(relative.display().to_string());
                }
            }
        }
    }
}

/// Read-only consistency check of a destination Studio has applied
/// into: every managed path is compared with its recorded hash, and
/// files Studio did not write are listed as unmanaged.
pub fn doctor(dest_dir: &Path) -> DoctorReport {
    let mut findings = Vec::new();
    let managed = read_managed_manifest(dest_dir);
    let last_transaction_id = list_transaction_ids(dest_dir).last().cloned();
    match &managed {
        None => findings.push(DoctorFinding {
            path: MANAGED_MANIFEST_FILE.into(),
            status: "no-manifest".into(),
            detail: "Studio has no managed-path manifest here; nothing was applied by Studio, or the manifest was deleted.".into(),
        }),
        Some(managed) => {
            for (path, recorded_hash) in &managed.files {
                match current_file_hash(&dest_dir.join(path)) {
                    Ok(None) => findings.push(DoctorFinding {
                        path: path.clone(),
                        status: "missing".into(),
                        detail: "Managed file is missing from disk.".into(),
                    }),
                    Ok(Some(hash)) if hash == *recorded_hash => findings.push(DoctorFinding {
                        path: path.clone(),
                        status: "ok".into(),
                        detail: "Matches the hash Studio last wrote.".into(),
                    }),
                    Ok(Some(_)) => findings.push(DoctorFinding {
                        path: path.clone(),
                        status: "modified".into(),
                        detail: "Content differs from what Studio last wrote (manual edit or another tool).".into(),
                    }),
                    Err(e) => findings.push(DoctorFinding {
                        path: path.clone(),
                        status: "modified".into(),
                        detail: e.message,
                    }),
                }
            }
            let mut on_disk = Vec::new();
            collect_files(dest_dir, dest_dir, &mut on_disk);
            on_disk.sort();
            for path in on_disk {
                if path == MANAGED_MANIFEST_FILE
                    || path.starts_with(&format!("{BACKUP_DIR}/"))
                    || managed.files.contains_key(&path)
                {
                    continue;
                }
                findings.push(DoctorFinding {
                    path,
                    status: "unmanaged".into(),
                    detail: "Not written by Studio; left untouched.".into(),
                });
            }
        }
    }
    let healthy = managed.is_some()
        && findings
            .iter()
            .all(|f| f.status == "ok" || f.status == "unmanaged");
    DoctorReport {
        dest_dir: dest_dir.display().to_string(),
        healthy,
        findings,
        last_transaction_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "scarlix-tx-test-{label}-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn entry(path: &str, before: Option<&str>, after: Option<&str>) -> TransactionEntry {
        TransactionEntry {
            path: path.into(),
            existed_before: before.is_some(),
            before_hash: before.map(|c| sha256_hex(c.as_bytes())),
            after_hash: after.map(|c| sha256_hex(c.as_bytes())),
        }
    }

    #[test]
    fn backup_commit_undo_roundtrip() {
        let dir = TempDir::new("roundtrip");
        fs::write(dir.0.join("a.txt"), "old").unwrap();
        let tx = Transaction::begin(
            &dir.0,
            "test",
            vec![
                entry("a.txt", Some("old"), Some("new")),
                entry("sub/b.txt", None, Some("created")),
            ],
        )
        .unwrap();
        assert_eq!(tx.id, "tx-0001");
        // Simulate the apply writes.
        fs::write(dir.0.join("a.txt"), "new").unwrap();
        fs::create_dir_all(dir.0.join("sub")).unwrap();
        fs::write(dir.0.join("sub/b.txt"), "created").unwrap();
        tx.commit().unwrap();

        let report = doctor(&dir.0);
        assert!(report.healthy, "{report:?}");
        assert_eq!(report.last_transaction_id.as_deref(), Some("tx-0001"));

        let undo = undo_last_transaction(&dir.0).unwrap();
        assert_eq!(undo.restored, vec!["a.txt"]);
        assert_eq!(undo.removed, vec!["sub/b.txt"]);
        assert_eq!(fs::read_to_string(dir.0.join("a.txt")).unwrap(), "old");
        assert!(!dir.0.join("sub/b.txt").exists());
        // Second undo: nothing left.
        assert_eq!(
            undo_last_transaction(&dir.0).unwrap_err().code,
            "TX_NOTHING_TO_UNDO"
        );
    }

    #[test]
    fn rollback_restores_after_partial_write() {
        let dir = TempDir::new("rollback");
        fs::write(dir.0.join("a.txt"), "old").unwrap();
        let tx = Transaction::begin(
            &dir.0,
            "test",
            vec![
                entry("a.txt", Some("old"), Some("new")),
                entry("b.txt", None, Some("created")),
            ],
        )
        .unwrap();
        fs::write(dir.0.join("a.txt"), "new").unwrap();
        fs::write(dir.0.join("b.txt"), "created").unwrap();
        tx.rollback().unwrap();
        assert_eq!(fs::read_to_string(dir.0.join("a.txt")).unwrap(), "old");
        assert!(!dir.0.join("b.txt").exists());
    }

    #[test]
    fn undo_refuses_when_file_changed_since_apply() {
        let dir = TempDir::new("conflict");
        let tx =
            Transaction::begin(&dir.0, "test", vec![entry("a.txt", None, Some("new"))]).unwrap();
        fs::write(dir.0.join("a.txt"), "new").unwrap();
        tx.commit().unwrap();
        fs::write(dir.0.join("a.txt"), "user edit").unwrap();
        assert_eq!(
            undo_last_transaction(&dir.0).unwrap_err().code,
            "TX_UNDO_CONFLICT"
        );
        assert_eq!(
            fs::read_to_string(dir.0.join("a.txt")).unwrap(),
            "user edit"
        );
    }

    #[test]
    fn doctor_reports_missing_modified_unmanaged() {
        let dir = TempDir::new("doctor");
        let tx = Transaction::begin(
            &dir.0,
            "test",
            vec![
                entry("a.txt", None, Some("a")),
                entry("b.txt", None, Some("b")),
            ],
        )
        .unwrap();
        fs::write(dir.0.join("a.txt"), "a").unwrap();
        fs::write(dir.0.join("b.txt"), "b").unwrap();
        tx.commit().unwrap();
        fs::remove_file(dir.0.join("a.txt")).unwrap();
        fs::write(dir.0.join("b.txt"), "changed").unwrap();
        fs::write(dir.0.join("mine.txt"), "user").unwrap();
        let report = doctor(&dir.0);
        assert!(!report.healthy);
        let status = |p: &str| {
            report
                .findings
                .iter()
                .find(|f| f.path == p)
                .map(|f| f.status.as_str())
        };
        assert_eq!(status("a.txt"), Some("missing"));
        assert_eq!(status("b.txt"), Some("modified"));
        assert_eq!(status("mine.txt"), Some("unmanaged"));
    }

    #[test]
    fn doctor_without_manifest() {
        let dir = TempDir::new("nomanifest");
        let report = doctor(&dir.0);
        assert!(!report.healthy);
        assert_eq!(report.findings[0].status, "no-manifest");
    }

    #[test]
    fn stale_begin_refused() {
        let dir = TempDir::new("stale");
        fs::write(dir.0.join("a.txt"), "actual").unwrap();
        let err = Transaction::begin(
            &dir.0,
            "test",
            vec![entry("a.txt", Some("planned"), Some("new"))],
        )
        .unwrap_err();
        assert_eq!(err.code, "TX_PLAN_STALE");
    }

    #[test]
    fn delete_transaction_undo_restores() {
        let dir = TempDir::new("delete");
        fs::write(dir.0.join("a.txt"), "old").unwrap();
        let tx =
            Transaction::begin(&dir.0, "test", vec![entry("a.txt", Some("old"), None)]).unwrap();
        fs::remove_file(dir.0.join("a.txt")).unwrap();
        tx.commit().unwrap();
        let undo = undo_last_transaction(&dir.0).unwrap();
        assert_eq!(undo.restored, vec!["a.txt"]);
        assert_eq!(fs::read_to_string(dir.0.join("a.txt")).unwrap(), "old");
    }
}
