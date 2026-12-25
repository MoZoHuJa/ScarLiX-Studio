//! Theme Engine (guide section 8, Milestone C): editor token
//! metadata, deterministic token serialization and the two-stage
//! export plan/apply flow (ADR-004).
//!
//! Export here is the *universal* theme export: the canonical
//! `theme/tokens.json` plus a `scarlix-export.json` manifest recording
//! project/format versions and content hashes. Target-specific export
//! (e.g. Noctalia) belongs to adapters (Milestone D) and is not
//! guessed here.
//!
//! Determinism: exported content contains no absolute paths and no
//! timestamps, keys are serialized in a stable order, so the same
//! project always exports byte-for-byte identical files.
//!
//! Safety: planning never writes. Applying re-validates the plan
//! (content hashes, allowed relative paths, token validity), refuses
//! to overwrite existing files without explicit approval, refuses a
//! stale plan when the destination changed since planning, and writes
//! atomically inside the destination directory only.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::project::ProjectManifest;
use crate::storage::{atomic_write, resolve_inside, ProjectError, DEFAULT_THEME_PATH};
use crate::theme::{ThemeTokens, REQUIRED_COLORS};
use crate::transaction::{Transaction, TransactionEntry};

pub const EXPORT_MANIFEST_FILE: &str = "scarlix-export.json";
pub const EXPORT_FORMAT: &str = "scarlix.theme-export";
pub const EXPORT_FORMAT_VERSION: &str = "1.0.0";

/// Editor metadata for one token. This is the single source of truth
/// for the token editor: the UI renders fields from this list instead
/// of duplicating token names and ranges in Svelte.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenMetadata {
    /// Dotted path into the tokens object, e.g. `colors.primary`.
    pub path: String,
    pub group: String,
    pub label: String,
    /// `color`, `number` or `text`.
    pub kind: String,
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
}

#[allow(clippy::too_many_arguments)]
fn meta(
    path: &str,
    group: &str,
    label: &str,
    kind: &str,
    required: bool,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
) -> TokenMetadata {
    TokenMetadata {
        path: path.to_string(),
        group: group.to_string(),
        label: label.to_string(),
        kind: kind.to_string(),
        required,
        min,
        max,
        step,
    }
}

/// All editable tokens with editor ranges. Ranges mirror validation
/// where validation has a finite bound; unbounded-above tokens carry
/// only a minimum so the editor never forbids a valid value.
pub fn token_metadata() -> Vec<TokenMetadata> {
    let mut out = Vec::new();
    for name in REQUIRED_COLORS {
        out.push(meta(
            &format!("colors.{name}"),
            "Colors",
            name,
            "color",
            true,
            None,
            None,
            None,
        ));
    }
    out.push(meta(
        "typography.family",
        "Typography",
        "Font family",
        "text",
        false,
        None,
        None,
        None,
    ));
    out.push(meta(
        "typography.sizeBase",
        "Typography",
        "Base size (px)",
        "number",
        false,
        Some(8.0),
        Some(32.0),
        Some(0.5),
    ));
    for (path, label) in [
        ("typography.weightRegular", "Weight regular"),
        ("typography.weightMedium", "Weight medium"),
        ("typography.weightBold", "Weight bold"),
    ] {
        out.push(meta(
            path,
            "Typography",
            label,
            "number",
            false,
            Some(100.0),
            Some(900.0),
            Some(50.0),
        ));
    }
    out.push(meta(
        "typography.lineHeight",
        "Typography",
        "Line height",
        "number",
        false,
        Some(1.0),
        Some(2.5),
        Some(0.05),
    ));
    for (path, label) in [
        ("shape.radiusSmall", "Radius small (px)"),
        ("shape.radiusMedium", "Radius medium (px)"),
        ("shape.radiusLarge", "Radius large (px)"),
        ("shape.borderWidth", "Border width (px)"),
    ] {
        out.push(meta(
            path,
            "Shape",
            label,
            "number",
            false,
            Some(0.0),
            None,
            Some(1.0),
        ));
    }
    for (path, label) in [
        ("spacing.xs", "Spacing xs (px)"),
        ("spacing.sm", "Spacing sm (px)"),
        ("spacing.md", "Spacing md (px)"),
        ("spacing.lg", "Spacing lg (px)"),
        ("spacing.xl", "Spacing xl (px)"),
    ] {
        out.push(meta(
            path,
            "Spacing",
            label,
            "number",
            false,
            Some(0.0),
            None,
            Some(1.0),
        ));
    }
    out.push(meta(
        "effects.panelOpacity",
        "Effects",
        "Panel opacity",
        "number",
        false,
        Some(0.0),
        Some(1.0),
        Some(0.01),
    ));
    out.push(meta(
        "effects.blurIntent",
        "Effects",
        "Blur intent (px)",
        "number",
        false,
        Some(0.0),
        None,
        Some(1.0),
    ));
    out
}

/// Canonical, deterministic serialization of theme tokens: stable key
/// order (struct fields, colors sorted by name), two-space indent,
/// trailing newline. Same tokens in, same bytes out.
pub fn canonical_tokens_json(tokens: &ThemeTokens) -> String {
    let mut text = serde_json::to_string_pretty(tokens).expect("tokens serialize");
    text.push('\n');
    text
}

pub fn content_hash(contents: &str) -> String {
    let digest = Sha256::digest(contents.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenDiff {
    pub path: String,
    /// `changed`, `added` or `removed`.
    pub change: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportFilePlan {
    /// Destination-relative path; only the two export files are allowed.
    pub relative_path: String,
    /// `create`, `replace` or `unchanged`.
    pub action: String,
    pub content: String,
    pub content_hash: String,
    /// Hash of the file currently at the destination, if it exists.
    /// Apply refuses when this no longer matches (stale plan).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub existing_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diff: Vec<TokenDiff>,
}

/// Immutable export plan (ADR-004). Produced by [`plan_export`],
/// shown to the user with its diff, then handed to [`apply_export`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPlan {
    /// Adapter that produced the plan (`scarlix.universal` for the
    /// built-in universal export).
    #[serde(default = "default_adapter_id")]
    pub adapter_id: String,
    #[serde(default)]
    pub adapter_version: String,
    pub project_id: String,
    pub project_name: String,
    pub project_version: String,
    pub format_version: String,
    pub dest_dir: String,
    pub files: Vec<ExportFilePlan>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

fn default_adapter_id() -> String {
    "scarlix.universal".to_string()
}

impl ExportPlan {
    pub fn needs_overwrite_approval(&self) -> bool {
        // Derived from hashes, never trusted from the action string
        // a (possibly fabricated) plan carries (audit V1).
        self.files.iter().any(|f| {
            f.existing_hash.is_some() && f.existing_hash.as_deref() != Some(f.content_hash.as_str())
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportApplyReport {
    pub dest_dir: String,
    pub written: Vec<String>,
    pub unchanged: Vec<String>,
    /// Transaction that backed up replaced files (Milestone G);
    /// `None` when nothing was written.
    pub transaction_id: Option<String>,
    pub backup_dir: Option<String>,
}

fn flatten_tokens(tokens: &ThemeTokens) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (name, value) in &tokens.colors {
        out.push((format!("colors.{name}"), value.clone()));
    }
    let value = serde_json::to_value(tokens).expect("tokens serialize");
    for group in ["typography", "shape", "spacing", "effects"] {
        if let Some(obj) = value.get(group).and_then(|g| g.as_object()) {
            for (key, v) in obj {
                out.push((
                    format!("{group}.{key}"),
                    v.to_string().trim_matches('"').to_string(),
                ));
            }
        }
    }
    out.sort();
    out
}

/// Per-token diff between two token sets (also used for AI proposal
/// review in `crate::ai`).
/// Public diff for the AI verify step (Milestone M3).
pub fn diff_tokens_pub(old: &ThemeTokens, new: &ThemeTokens) -> Vec<TokenDiff> {
    diff_tokens(old, new)
}

pub(crate) fn diff_tokens(old: &ThemeTokens, new: &ThemeTokens) -> Vec<TokenDiff> {
    let old_flat = flatten_tokens(old);
    let new_flat = flatten_tokens(new);
    let mut diff = Vec::new();
    for (path, new_value) in &new_flat {
        match old_flat.iter().find(|(p, _)| p == path) {
            None => diff.push(TokenDiff {
                path: path.clone(),
                change: "added".into(),
                old_value: None,
                new_value: Some(new_value.clone()),
            }),
            Some((_, old_value)) if old_value != new_value => diff.push(TokenDiff {
                path: path.clone(),
                change: "changed".into(),
                old_value: Some(old_value.clone()),
                new_value: Some(new_value.clone()),
            }),
            _ => {}
        }
    }
    for (path, old_value) in &old_flat {
        if !new_flat.iter().any(|(p, _)| p == path) {
            diff.push(TokenDiff {
                path: path.clone(),
                change: "removed".into(),
                old_value: Some(old_value.clone()),
                new_value: None,
            });
        }
    }
    diff.sort_by(|a, b| a.path.cmp(&b.path));
    diff
}

fn export_manifest_json(
    manifest: &ProjectManifest,
    tokens: &ThemeTokens,
    tokens_hash: &str,
) -> String {
    // BTreeMap-backed serde_json::Map keeps keys sorted; no timestamp
    // and no absolute paths, so the manifest is deterministic too.
    let value = serde_json::json!({
        "format": EXPORT_FORMAT,
        "formatVersion": EXPORT_FORMAT_VERSION,
        "project": {
            "id": manifest.project.id,
            "name": manifest.project.name,
            "version": manifest.project.version,
        },
        "sudpFormatVersion": manifest.format_version,
        "tokenSchemaVersion": tokens.schema_version,
        "files": [
            { "path": DEFAULT_THEME_PATH, "sha256": tokens_hash },
        ],
    });
    let mut text = serde_json::to_string_pretty(&value).expect("export manifest serializes");
    text.push('\n');
    text
}

/// Deterministic export manifest for adapter exports: project and
/// adapter identity plus content hashes, no paths/timestamps.
pub fn adapter_export_manifest_json(
    manifest: &ProjectManifest,
    adapter_id: &str,
    adapter_version: &str,
    files: &[(&str, &str)],
) -> String {
    adapter_export_manifest_json_ext(manifest, adapter_id, adapter_version, files, None, None)
}

/// [`adapter_export_manifest_json`] with Milestone H3 provenance and
/// the schema-driven options the export was rendered with. JSON
/// targets cannot carry a comment header, so this sidecar manifest
/// is where their provenance lives. Both extras are deterministic
/// values supplied by the adapter; no timestamps, no absolute paths.
pub fn adapter_export_manifest_json_ext(
    manifest: &ProjectManifest,
    adapter_id: &str,
    adapter_version: &str,
    files: &[(&str, &str)],
    provenance: Option<serde_json::Value>,
    options: Option<serde_json::Value>,
) -> String {
    let mut value = serde_json::json!({
        "format": EXPORT_FORMAT,
        "formatVersion": EXPORT_FORMAT_VERSION,
        "adapter": { "id": adapter_id, "version": adapter_version },
        "project": {
            "id": manifest.project.id,
            "name": manifest.project.name,
            "version": manifest.project.version,
        },
        "sudpFormatVersion": manifest.format_version,
        "files": files.iter().map(|(path, hash)| {
            serde_json::json!({ "path": path, "sha256": hash })
        }).collect::<Vec<_>>(),
    });
    if let Some(provenance) = provenance {
        value["provenance"] = provenance;
    }
    if let Some(options) = options {
        value["options"] = options;
    }
    let mut text = serde_json::to_string_pretty(&value).expect("export manifest serializes");
    text.push('\n');
    text
}

pub fn plan_file(
    dest_dir: &Path,
    relative_path: &str,
    content: String,
    new_tokens: Option<&ThemeTokens>,
    warnings: &mut Vec<String>,
) -> Result<ExportFilePlan, ProjectError> {
    let hash = content_hash(&content);
    // When the destination exists, refuse symlinked escapes already at
    // planning time, not only at apply time.
    if dest_dir.is_dir() {
        resolve_inside(dest_dir, relative_path)?;
    }
    let dest = dest_dir.join(relative_path);
    let (action, existing_hash, diff) = if dest.is_file() {
        // Hash bytes, not UTF-8 text: a binary file at the destination
        // is a replace plan, not an IO error (audit S2).
        let existing_bytes = fs::read(&dest).map_err(|e| {
            ProjectError::new(
                "IO_ERROR",
                format!("reading existing {}: {e}", dest.display()),
            )
        })?;
        let existing_hash = crate::transaction::sha256_hex(&existing_bytes);
        let existing = String::from_utf8_lossy(&existing_bytes).into_owned();
        if existing_hash == hash {
            ("unchanged".to_string(), Some(existing_hash), Vec::new())
        } else {
            let diff = match new_tokens {
                Some(new_tokens) => match ThemeTokens::from_json(&existing) {
                    Ok(old_tokens) => diff_tokens(&old_tokens, new_tokens),
                    Err(_) => {
                        warnings.push(format!(
                            "{relative_path} exists but is not valid theme tokens; \
                             it would be replaced wholesale"
                        ));
                        Vec::new()
                    }
                },
                None => Vec::new(),
            };
            ("replace".to_string(), Some(existing_hash), diff)
        }
    } else if dest.exists() {
        return Err(ProjectError::new(
            "EXPORT_DEST_INVALID",
            format!("{} exists and is not a file", dest.display()),
        ));
    } else {
        ("create".to_string(), None, Vec::new())
    };
    Ok(ExportFilePlan {
        relative_path: relative_path.to_string(),
        action,
        content,
        content_hash: hash,
        existing_hash,
        diff,
    })
}

/// Build an export plan for `manifest` + `tokens` into `dest_dir`.
/// Planning never writes; the destination may not exist yet.
pub fn plan_export(
    manifest: &ProjectManifest,
    tokens: &ThemeTokens,
    dest_dir: &Path,
) -> Result<ExportPlan, ProjectError> {
    let mut issues = manifest.validate();
    issues.extend(tokens.validate());
    if !issues.is_empty() {
        return Err(ProjectError::invalid(issues));
    }
    if dest_dir.exists() && !dest_dir.is_dir() {
        return Err(ProjectError::new(
            "EXPORT_DEST_INVALID",
            format!("{} exists and is not a directory", dest_dir.display()),
        ));
    }

    let mut warnings = Vec::new();
    let tokens_content = canonical_tokens_json(tokens);
    let tokens_hash = content_hash(&tokens_content);
    let manifest_content = export_manifest_json(manifest, tokens, &tokens_hash);

    let files = vec![
        plan_file(
            dest_dir,
            DEFAULT_THEME_PATH,
            tokens_content,
            Some(tokens),
            &mut warnings,
        )?,
        plan_file(
            dest_dir,
            EXPORT_MANIFEST_FILE,
            manifest_content,
            None,
            &mut warnings,
        )?,
    ];
    if files.iter().any(|f| f.action == "replace") {
        warnings.push(
            "existing files at the destination would be replaced; \
             explicit approval is required to apply"
                .into(),
        );
    }
    Ok(ExportPlan {
        adapter_id: default_adapter_id(),
        adapter_version: crate::VERSION.to_string(),
        project_id: manifest.project.id.clone(),
        project_name: manifest.project.name.clone(),
        project_version: manifest.project.version.clone(),
        format_version: manifest.format_version.clone(),
        dest_dir: dest_dir.display().to_string(),
        files,
        warnings,
    })
}

/// Apply a previously produced plan. Re-validates everything: only
/// the two known export files, content hashes, token validity, the
/// destination still matching the plan (stale plans are refused),
/// and explicit approval before any existing file is replaced.
/// Writes are atomic and confined to the destination directory.
pub fn apply_export(
    plan: &ExportPlan,
    approve_overwrite: bool,
) -> Result<ExportApplyReport, ProjectError> {
    if plan.adapter_id != "scarlix.universal" {
        return Err(ProjectError::new(
            "EXPORT_PLAN_INVALID",
            format!(
                "universal export plan has unexpected adapter id {:?}",
                plan.adapter_id
            ),
        ));
    }
    apply_export_plan(plan, approve_overwrite, &|file| {
        if file.relative_path != DEFAULT_THEME_PATH && file.relative_path != EXPORT_MANIFEST_FILE {
            return Err(ProjectError::new(
                "EXPORT_PLAN_INVALID",
                format!(
                    "universal export may only write {DEFAULT_THEME_PATH} and {EXPORT_MANIFEST_FILE}, not {:?}",
                    file.relative_path
                ),
            ));
        }
        if file.relative_path == DEFAULT_THEME_PATH {
            let tokens = ThemeTokens::from_json(&file.content).map_err(|e| {
                ProjectError::new("EXPORT_PLAN_INVALID", format!("planned tokens: {e}"))
            })?;
            let issues = tokens.validate();
            if !issues.is_empty() {
                return Err(ProjectError::invalid(issues));
            }
        }
        Ok(())
    })
}

/// Generic ADR-004 apply shared by the universal export and target
/// adapters. `validate_file` lets the producing adapter re-check its
/// own planned content; path safety, hashes, staleness and overwrite
/// approval are enforced here for every adapter.
pub fn apply_export_plan(
    plan: &ExportPlan,
    approve_overwrite: bool,
    validate_file: &dyn Fn(&ExportFilePlan) -> Result<(), ProjectError>,
) -> Result<ExportApplyReport, ProjectError> {
    apply_export_plan_with_hook(plan, approve_overwrite, validate_file, &|_| Ok(()))
}

/// [`apply_export_plan`] with a hook invoked after each file write.
/// The hook exists so tests can inject a mid-apply failure and prove
/// rollback; production callers use [`apply_export_plan`].
pub fn apply_export_plan_with_hook(
    plan: &ExportPlan,
    approve_overwrite: bool,
    validate_file: &dyn Fn(&ExportFilePlan) -> Result<(), ProjectError>,
    after_write: &dyn Fn(&str) -> Result<(), ProjectError>,
) -> Result<ExportApplyReport, ProjectError> {
    let dest_dir = PathBuf::from(&plan.dest_dir);
    if plan.files.is_empty() {
        return Err(ProjectError::new(
            "EXPORT_PLAN_INVALID",
            "export plan contains no files",
        ));
    }
    if plan.files.len() > 512 {
        return Err(ProjectError::new(
            "EXPORT_PLAN_INVALID",
            "export plan contains more than 512 files",
        ));
    }
    let mut seen_paths = std::collections::BTreeSet::new();
    let mut total_bytes: usize = 0;
    for file in &plan.files {
        if !crate::validate::is_safe_relative_path(&file.relative_path)
            || crate::validate::is_reserved_bookkeeping_path(&file.relative_path)
        {
            return Err(ProjectError::new(
                "EXPORT_PLAN_INVALID",
                format!("unsafe or reserved export path {:?}", file.relative_path),
            ));
        }
        if !seen_paths.insert(file.relative_path.clone()) {
            return Err(ProjectError::new(
                "EXPORT_PLAN_INVALID",
                format!("duplicate export path {:?}", file.relative_path),
            ));
        }
        if file.content.len() > 4 * 1024 * 1024 {
            return Err(ProjectError::new(
                "EXPORT_PLAN_INVALID",
                format!("export file {} exceeds the 4 MiB limit", file.relative_path),
            ));
        }
        total_bytes = total_bytes.saturating_add(file.content.len());
        if total_bytes > 32 * 1024 * 1024 {
            return Err(ProjectError::new(
                "EXPORT_PLAN_INVALID",
                "export plan exceeds the 32 MiB total limit",
            ));
        }
        validate_file(file)?;
        if content_hash(&file.content) != file.content_hash {
            return Err(ProjectError::new(
                "EXPORT_PLAN_INVALID",
                format!(
                    "content hash mismatch for {}; the plan was altered after planning",
                    file.relative_path
                ),
            ));
        }
        // The destination must still look like it did at planning time.
        let dest = dest_dir.join(&file.relative_path);
        let current_hash = if dest.is_file() {
            Some(crate::transaction::sha256_hex(&fs::read(&dest).map_err(
                |e| ProjectError::new("IO_ERROR", format!("reading {}: {e}", dest.display())),
            )?))
        } else if dest.exists() {
            return Err(ProjectError::new(
                "EXPORT_DEST_INVALID",
                format!("{} exists and is not a file", dest.display()),
            ));
        } else {
            None
        };
        if current_hash != file.existing_hash {
            return Err(ProjectError::new(
                "EXPORT_PLAN_STALE",
                format!(
                    "{} changed since the plan was made; plan the export again",
                    file.relative_path
                ),
            ));
        }
        // Derive the action from actual state; a fabricated plan
        // claiming "create"/"unchanged" over an existing different
        // file must not bypass overwrite approval (audit V1).
        let derived_action = match &current_hash {
            None => "create",
            Some(hash) if *hash == file.content_hash => "unchanged",
            Some(_) => "replace",
        };
        if file.action != derived_action {
            return Err(ProjectError::new(
                "EXPORT_PLAN_INVALID",
                format!(
                    "export action {:?} for {} does not match the destination state ({derived_action}); plan again",
                    file.action, file.relative_path
                ),
            ));
        }
    }
    if plan.needs_overwrite_approval() && !approve_overwrite {
        return Err(ProjectError::new(
            "EXPORT_OVERWRITE_NOT_APPROVED",
            "existing files would be replaced; explicit approval is required",
        ));
    }

    fs::create_dir_all(&dest_dir).map_err(|e| {
        ProjectError::new("IO_ERROR", format!("creating {}: {e}", dest_dir.display()))
    })?;

    // Milestone G: the whole apply is one transaction. Replaced
    // files are backed up before the first write; any failure rolls
    // the destination back to its pre-apply state, and a committed
    // transaction can be undone later.
    let changed: Vec<&ExportFilePlan> = plan
        .files
        .iter()
        .filter(|f| f.action != "unchanged")
        .collect();
    let transaction = if changed.is_empty() {
        None
    } else {
        let entries = changed
            .iter()
            .map(|f| TransactionEntry {
                path: f.relative_path.clone(),
                existed_before: f.existing_hash.is_some(),
                before_hash: f.existing_hash.clone(),
                after_hash: Some(f.content_hash.clone()),
            })
            .collect();
        Some(Transaction::begin(
            &dest_dir,
            &format!("export:{}", plan.adapter_id),
            entries,
        )?)
    };

    let write_all = |written: &mut Vec<String>, unchanged: &mut Vec<String>| {
        // Tokens first, export manifest last: the manifest on disk then
        // always describes a complete export.
        let mut ordered: Vec<&ExportFilePlan> = plan.files.iter().collect();
        ordered.sort_by_key(|f| f.relative_path == EXPORT_MANIFEST_FILE);
        for file in ordered {
            if file.action == "unchanged" {
                unchanged.push(file.relative_path.clone());
                continue;
            }
            let dest = resolve_inside(&dest_dir, &file.relative_path)?;
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| {
                    ProjectError::new("IO_ERROR", format!("creating {}: {e}", parent.display()))
                })?;
                // Re-resolve after creating parents (symlink safety, as in storage).
                let dest = resolve_inside(&dest_dir, &file.relative_path)?;
                atomic_write(&dest, &file.content)?;
            } else {
                atomic_write(&dest, &file.content)?;
            }
            written.push(file.relative_path.clone());
            after_write(&file.relative_path)?;
        }
        Ok::<(), ProjectError>(())
    };
    let mut written = Vec::new();
    let mut unchanged = Vec::new();
    if let Err(error) = write_all(&mut written, &mut unchanged) {
        if let Some(tx) = &transaction {
            if let Err(rollback_error) = tx.rollback() {
                return Err(ProjectError::new(
                    "EXPORT_ROLLBACK_FAILED",
                    format!(
                        "apply failed ({error}) and rollback also failed ({rollback_error}); destination may be partially applied, backup is in {}",
                        tx.backup_dir.display()
                    ),
                ));
            }
        }
        return Err(error);
    }
    let (transaction_id, backup_dir) = match &transaction {
        Some(tx) => {
            if let Err(commit_error) = tx.commit() {
                // Files are written but bookkeeping failed: roll back
                // rather than report success or leave silent partial
                // state (audit V6).
                return Err(match tx.rollback() {
                    Ok(()) => ProjectError::new(
                        "EXPORT_COMMIT_FAILED",
                        format!(
                            "apply bookkeeping failed ({commit_error}); written files were rolled back"
                        ),
                    ),
                    Err(rollback_error) => ProjectError::new(
                        "EXPORT_ROLLBACK_FAILED",
                        format!(
                            "apply bookkeeping failed ({commit_error}) and rollback also failed ({rollback_error}); backup is in {}",
                            tx.backup_dir.display()
                        ),
                    ),
                });
            }
            (
                Some(tx.id.clone()),
                Some(tx.backup_dir.display().to_string()),
            )
        }
        None => (None, None),
    };
    Ok(ExportApplyReport {
        dest_dir: plan.dest_dir.clone(),
        written,
        unchanged,
        transaction_id,
        backup_dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Content, ProjectMeta, ProjectType};
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "scarlix-theme-test-{label}-{}-{}",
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

    fn manifest() -> ProjectManifest {
        ProjectManifest {
            schema: None,
            format: "SUDP".into(),
            format_version: "1.0.0".into(),
            project: ProjectMeta {
                id: "org.example.test-theme".into(),
                name: "Test".into(),
                description: None,
                version: "0.1.0".into(),
                project_type: ProjectType::Theme,
                license: None,
                authors: Vec::new(),
            },
            targets: Vec::new(),
            content: Content {
                theme: Some(DEFAULT_THEME_PATH.into()),
                widgets: Vec::new(),
                plugins: Vec::new(),
                ..Default::default()
            },
            assets: Vec::new(),
            extensions: BTreeMap::new(),
            extra: BTreeMap::new(),
        }
    }

    fn tokens() -> ThemeTokens {
        ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap()
    }

    #[test]
    fn metadata_covers_all_tokens() {
        let metadata = token_metadata();
        // 12 colors + family/sizeBase/3 weights/lineHeight (6)
        // + shape 4 + spacing 5 + effects 2.
        assert_eq!(metadata.len(), 29);
        assert_eq!(
            metadata.iter().filter(|m| m.kind == "color").count(),
            REQUIRED_COLORS.len()
        );
        assert!(metadata.iter().all(|m| !m.path.is_empty()));
    }

    #[test]
    fn canonical_serialization_is_deterministic() {
        let a = canonical_tokens_json(&tokens());
        // Same tokens parsed from differently ordered JSON.
        let shuffled = r##"{"effects":{"blurIntent":18,"panelOpacity":0.94},
            "spacing":{"xl":24,"lg":16,"md":12,"sm":8,"xs":4},
            "shape":{"borderWidth":1,"radiusLarge":16,"radiusMedium":10,"radiusSmall":6},
            "typography":{"weightBold":700,"weightMedium":500,"weightRegular":400,"sizeBase":14,"family":"Inter"},
            "colors":{"danger":"#E47783","warning":"#E8B75A","success":"#63C995","border":"#343C50","textMuted":"#A7AEC0","text":"#F1F1F8","accent":"#F0B66A","secondary":"#59D6D1","primary":"#9B87FF","surfaceElevated":"#242B3B","surface":"#191E2B","background":"#10131C"},
            "schemaVersion":"1.0.0"}"##;
        let b = canonical_tokens_json(&ThemeTokens::from_json(shuffled).unwrap());
        assert_eq!(a, b);
        assert_eq!(a, canonical_tokens_json(&tokens()));
        assert!(a.ends_with('\n'));
    }

    #[test]
    fn plan_create_then_apply_writes_export() {
        let tmp = TempDir::new("create");
        let dest = tmp.path().join("export");
        let plan = plan_export(&manifest(), &tokens(), &dest).unwrap();
        assert!(!plan.needs_overwrite_approval());
        assert!(plan.files.iter().all(|f| f.action == "create"));
        // Planning writes nothing.
        assert!(!dest.exists());

        let report = apply_export(&plan, false).unwrap();
        assert_eq!(report.written.len(), 2);
        let exported = fs::read_to_string(dest.join(DEFAULT_THEME_PATH)).unwrap();
        assert_eq!(exported, canonical_tokens_json(&tokens()));
        let export_manifest = fs::read_to_string(dest.join(EXPORT_MANIFEST_FILE)).unwrap();
        assert!(export_manifest.contains("\"org.example.test-theme\""));
        assert!(export_manifest.contains(&content_hash(&exported)));
        // No absolute paths or timestamps in exported content.
        assert!(!export_manifest.contains(&dest.display().to_string()));

        // Re-planning over the same export is a no-op plan.
        let plan2 = plan_export(&manifest(), &tokens(), &dest).unwrap();
        assert!(plan2.files.iter().all(|f| f.action == "unchanged"));
        let report2 = apply_export(&plan2, false).unwrap();
        assert!(report2.written.is_empty());
        assert_eq!(report2.unchanged.len(), 2);
    }

    #[test]
    fn plan_replace_shows_token_diff_and_needs_approval() {
        let tmp = TempDir::new("replace");
        let dest = tmp.path().join("export");
        apply_export(&plan_export(&manifest(), &tokens(), &dest).unwrap(), false).unwrap();

        let mut changed = tokens();
        changed.colors.insert("primary".into(), "#FF0000".into());
        changed.effects.as_mut().unwrap().panel_opacity = Some(0.5);
        let plan = plan_export(&manifest(), &changed, &dest).unwrap();
        assert!(plan.needs_overwrite_approval());
        let tokens_file = &plan.files[0];
        assert_eq!(tokens_file.action, "replace");
        assert!(tokens_file.diff.iter().any(|d| d.path == "colors.primary"
            && d.change == "changed"
            && d.new_value.as_deref() == Some("#FF0000")));
        assert!(tokens_file
            .diff
            .iter()
            .any(|d| d.path == "effects.panelOpacity" && d.change == "changed"));

        // Without approval: refused, destination untouched.
        let before = fs::read_to_string(dest.join(DEFAULT_THEME_PATH)).unwrap();
        let err = apply_export(&plan, false).unwrap_err();
        assert_eq!(err.code, "EXPORT_OVERWRITE_NOT_APPROVED");
        assert_eq!(
            fs::read_to_string(dest.join(DEFAULT_THEME_PATH)).unwrap(),
            before
        );

        // With approval: written.
        let report = apply_export(&plan, true).unwrap();
        assert_eq!(report.written.len(), 2);
        assert_eq!(
            fs::read_to_string(dest.join(DEFAULT_THEME_PATH)).unwrap(),
            canonical_tokens_json(&changed)
        );
    }

    #[test]
    fn stale_or_altered_plan_refused() {
        let tmp = TempDir::new("stale");
        let dest = tmp.path().join("export");
        let plan = plan_export(&manifest(), &tokens(), &dest).unwrap();

        // Destination changed after planning.
        fs::create_dir_all(dest.join("theme")).unwrap();
        fs::write(dest.join(DEFAULT_THEME_PATH), "{}").unwrap();
        assert_eq!(
            apply_export(&plan, true).unwrap_err().code,
            "EXPORT_PLAN_STALE"
        );

        // Plan content altered after planning (hash no longer matches).
        let mut altered = plan_export(&manifest(), &tokens(), &tmp.path().join("other")).unwrap();
        altered.files[0].content = "{}".into();
        assert_eq!(
            apply_export(&altered, true).unwrap_err().code,
            "EXPORT_PLAN_INVALID"
        );

        // Unexpected file in the plan (traversal attempt).
        let mut evil = plan_export(&manifest(), &tokens(), &tmp.path().join("third")).unwrap();
        evil.files[0].relative_path = "../escape.json".into();
        assert_eq!(
            apply_export(&evil, true).unwrap_err().code,
            "EXPORT_PLAN_INVALID"
        );
        assert!(!tmp.path().join("escape.json").exists());
    }

    #[test]
    fn transactional_apply_undo_and_rollback() {
        let tmp = TempDir::new("tx");
        let dest = tmp.path().join("export");
        // First apply creates files inside a transaction.
        let plan = plan_export(&manifest(), &tokens(), &dest).unwrap();
        let report = apply_export(&plan, false).unwrap();
        assert_eq!(report.transaction_id.as_deref(), Some("tx-0001"));
        assert!(dest
            .join(crate::transaction::MANAGED_MANIFEST_FILE)
            .is_file());
        assert!(crate::transaction::doctor(&dest).healthy);

        // Second apply replaces tokens; undo restores the first state.
        let mut changed = tokens();
        changed.colors.insert("primary".into(), "#000000".into());
        let plan2 = plan_export(&manifest(), &changed, &dest).unwrap();
        let report2 = apply_export(&plan2, true).unwrap();
        assert_eq!(report2.transaction_id.as_deref(), Some("tx-0002"));
        let undo = crate::transaction::undo_last_transaction(&dest).unwrap();
        assert_eq!(undo.transaction_id, "tx-0002");
        let restored = fs::read_to_string(dest.join(DEFAULT_THEME_PATH)).unwrap();
        assert_eq!(restored, canonical_tokens_json(&tokens()));

        // Mid-apply failure rolls back already-written files.
        let plan3 = plan_export(&manifest(), &changed, &dest).unwrap();
        let err = apply_export_plan_with_hook(&plan3, true, &|_| Ok(()), &|_| {
            Err(ProjectError::new("IO_ERROR", "injected failure"))
        })
        .unwrap_err();
        assert_eq!(err.code, "IO_ERROR");
        let after = fs::read_to_string(dest.join(DEFAULT_THEME_PATH)).unwrap();
        assert_eq!(after, canonical_tokens_json(&tokens()));
    }

    #[test]
    fn fabricated_create_action_cannot_bypass_overwrite_approval() {
        let tmp = TempDir::new("fabricated");
        let dest = tmp.path().join("export");
        let plan = plan_export(&manifest(), &tokens(), &dest).unwrap();
        apply_export(&plan, false).unwrap();
        // Fabricated plan: correct existing hash, lying action.
        let mut changed = tokens();
        changed.colors.insert("primary".into(), "#000000".into());
        let mut evil = plan_export(&manifest(), &changed, &dest).unwrap();
        assert!(evil.needs_overwrite_approval());
        for file in &mut evil.files {
            if file.action == "replace" {
                file.action = "create".into();
            }
        }
        // Derived approval need survives the lie...
        assert!(evil.needs_overwrite_approval());
        // ...and apply refuses the mismatched action outright.
        assert_eq!(
            apply_export(&evil, false).unwrap_err().code,
            "EXPORT_PLAN_INVALID"
        );
        // Reserved bookkeeping path refused.
        let mut reserved = plan_export(&manifest(), &tokens(), &tmp.path().join("r")).unwrap();
        reserved.files[0].relative_path = ".scarlix-managed.json".into();
        assert_eq!(
            apply_export(&reserved, true).unwrap_err().code,
            "EXPORT_PLAN_INVALID"
        );
    }

    #[test]
    fn invalid_tokens_cannot_be_planned() {
        let tmp = TempDir::new("invalid");
        let mut bad = tokens();
        bad.colors.insert("primary".into(), "purple".into());
        let err = plan_export(&manifest(), &bad, &tmp.path().join("export")).unwrap_err();
        assert_eq!(err.code, "PROJECT_INVALID");
        assert!(!err.issues.is_empty());
    }
}
