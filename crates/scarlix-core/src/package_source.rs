//! Package sources, catalogs and lockfiles (Milestone K1 + K2).
//!
//! A *source* is a git repository or a local directory that carries
//! a `catalog.toml` index and one directory per plugin with a
//! `plugin.toml` manifest — the distribution shape the Noctalia
//! community ecosystem already uses (verified manifest fields:
//! `id = "<author>/<plugin>"`, `name`, `version`, `plugin_api`,
//! optional `author`, `license`, `description`, `tags`,
//! `dependencies`; see `docs/adapters/noctalia-plugin-verification.md`).
//!
//! Rules enforced here:
//! - the built-in community-plugins source is a *definition only*.
//!   Nothing is fetched, cloned or installed automatically, ever;
//! - reading a catalog is offline and read-only: it works on a local
//!   directory / already-cloned git checkout and executes nothing;
//! - network access happens only in [`refresh_source`] with an
//!   explicit `approve_network` from the UI, over HTTPS, with git's
//!   credential prompting disabled;
//! - installing a component is an explicit plan/apply into a
//!   user-chosen library directory. Studio never enables a plugin
//!   in Noctalia and never executes plugin code. The plan carries
//!   the per-plugin license, declared dependencies and the
//!   unsandboxed-code warning, and `native` installs require an
//!   explicit acknowledgement;
//! - a missing `license` in `plugin.toml` is reported as unknown.
//!   Upstream docs default it to MIT, but a default is not a legal
//!   grant, so Studio never invents one.
//!
//! Lockfiles (K2) pin exact source commits per component under a
//! namespaced `author.name` id, with a `stable` or `rolling`
//! channel. Rolling still records the exact commit that was
//! installed; it only changes how updates are offered.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::package::PackageFileEntry;
use crate::package_trust::{
    assess_trust, validate_trust_level, TrustAssessment, COMPONENT_RECORD_FILE,
};
use crate::storage::{atomic_write_bytes, resolve_inside, ProjectError};
use crate::transaction::{sha256_hex, Transaction, TransactionEntry};
use crate::validate::{is_safe_relative_path, is_semver, ValidationError};

pub const CATALOG_FILE: &str = "catalog.toml";
pub const PLUGIN_MANIFEST_FILE: &str = "plugin.toml";
pub const LOCKFILE_FORMAT: &str = "scarlix.lockfile";
pub const LOCKFILE_VERSION: &str = "1.0.0";
pub const COMMUNITY_SOURCE_ID: &str = "noctalia-community-plugins";
pub const COMMUNITY_SOURCE_URL: &str = "https://github.com/noctalia-dev/community-plugins";

const MAX_CATALOG_BYTES: u64 = 8 * 1024 * 1024;
const MAX_COMPONENT_FILES: usize = 512;
const MAX_COMPONENT_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_COMPONENT_TOTAL_BYTES: u64 = 64 * 1024 * 1024;
const GIT_TIMEOUT: Duration = Duration::from_secs(120);

// ---------------------------------------------------------------------------
// Source definitions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceDefinition {
    pub id: String,
    pub name: String,
    /// `git` (remote HTTPS repository) or `local-directory`.
    pub kind: String,
    /// HTTPS git URL for `git`, filesystem path for `local-directory`.
    pub location: String,
    /// `stable` (pinned commits, updates only when asked) or
    /// `rolling` (follow the source head; installs still pin the
    /// exact commit in the lockfile).
    pub channel: String,
    /// True for the built-in definition shipped with Studio. It is
    /// metadata only until the user explicitly refreshes it.
    #[serde(default)]
    pub built_in: bool,
    pub description: Option<String>,
}

/// The default source list: community-plugins as a definition only.
/// Nothing here has been fetched; the UI must say so.
pub fn default_sources() -> Vec<SourceDefinition> {
    vec![SourceDefinition {
        id: COMMUNITY_SOURCE_ID.into(),
        name: "Noctalia Community Plugins".into(),
        kind: "git".into(),
        location: COMMUNITY_SOURCE_URL.into(),
        channel: "rolling".into(),
        built_in: true,
        description: Some(
            "Official community plugin source (git repository with a catalog.toml index). Definition only — Studio downloads nothing until you explicitly refresh this source, and installs nothing until you pick a plugin and approve its plan. Each plugin carries its own license in plugin.toml.".into(),
        ),
    }]
}

fn is_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

/// Validate a source definition. Remote git sources must be plain
/// HTTPS URLs without embedded credentials — a URL with a password
/// or token in it is refused so secrets never land in source lists,
/// lockfiles or logs.
pub fn validate_source(source: &SourceDefinition) -> Vec<ValidationError> {
    let mut errors = Vec::new();
    let mut err = |path: &str, message: String| {
        errors.push(ValidationError::new(path, message));
    };
    if !is_slug(&source.id) {
        err(
            "id",
            format!("invalid source id {:?} (lowercase slug)", source.id),
        );
    }
    if source.name.trim().is_empty() {
        err("name", "required".into());
    }
    if source.channel != "stable" && source.channel != "rolling" {
        err(
            "channel",
            format!("must be stable or rolling, got {:?}", source.channel),
        );
    }
    match source.kind.as_str() {
        "git" => {
            let url = source.location.trim();
            if !url.starts_with("https://") {
                err(
                    "location",
                    "git sources must be https:// URLs (ssh/file/ext transports are refused)"
                        .into(),
                );
            } else {
                let rest = &url["https://".len()..];
                let authority = rest.split('/').next().unwrap_or("");
                if authority.contains('@') {
                    err(
                        "location",
                        "git URL must not embed credentials; remove the userinfo part".into(),
                    );
                }
                if authority.is_empty() || !authority.contains('.') {
                    err("location", format!("git URL host looks invalid: {url:?}"));
                }
                if url.chars().any(|c| c.is_whitespace() || c == '\n') {
                    err("location", "git URL must not contain whitespace".into());
                }
            }
        }
        "local-directory" => {
            if source.location.trim().is_empty() {
                err("location", "local directory path is required".into());
            }
        }
        other => err(
            "kind",
            format!("must be git or local-directory, got {other:?}"),
        ),
    }
    errors
}

/// Namespaced component id `author.name` from an `author/name`
/// plugin id or free-form author + name. Both parts are slugified;
/// collisions between different authors are impossible by
/// construction, which is the point of the namespace.
pub fn namespace_id(author: &str, name: &str) -> Option<String> {
    let slug = |s: &str| -> String {
        let mut out = String::new();
        let mut last_dash = false;
        for c in s.chars() {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_alphanumeric() {
                out.push(c);
                last_dash = false;
            } else if !out.is_empty() && !last_dash {
                out.push('-');
                last_dash = true;
            }
        }
        out.trim_matches('-').to_string()
    };
    let author = slug(author);
    let name = slug(name);
    if author.is_empty() || name.is_empty() {
        None
    } else {
        Some(format!("{author}.{name}"))
    }
}

pub fn is_namespace_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split('.').collect();
    parts.len() == 2 && parts.iter().all(|p| is_slug(p))
}

pub fn is_commit_hash(s: &str) -> bool {
    (s.len() == 40 || s.len() == 64) && s.chars().all(|c| c.is_ascii_hexdigit())
}

// ---------------------------------------------------------------------------
// Minimal tolerant TOML reading (scalar + string-array values)
// ---------------------------------------------------------------------------

/// One parsed TOML table: scalar/array values by key. Deliberately
/// tiny — Studio reads the verified manifest fields, ignores
/// everything else, and reports missing fields as unknown instead
/// of guessing an upstream catalog schema.
type TomlTable = BTreeMap<String, TomlValue>;

#[derive(Debug, Clone, PartialEq)]
enum TomlValue {
    Str(String),
    Int(i64),
    Bool(bool),
    Array(Vec<String>),
}

fn parse_toml_value(raw: &str) -> Option<TomlValue> {
    let raw = raw.trim();
    // Strip a trailing comment outside quotes (simple, sufficient
    // for manifest scalars).
    if let Some(inner) = raw
        .strip_prefix('"')
        .and_then(|v| v.rsplit('"').nth(1).map(|_| v))
    {
        // inner is everything after the first quote; take up to the
        // closing quote.
        if let Some(end) = inner.find('"') {
            return Some(TomlValue::Str(unescape_basic(&inner[..end])));
        }
        return None;
    }
    if let Some(inner) = raw.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        return Some(TomlValue::Str(inner.to_string()));
    }
    let raw = raw.split('#').next().unwrap_or("").trim();
    if raw == "true" {
        return Some(TomlValue::Bool(true));
    }
    if raw == "false" {
        return Some(TomlValue::Bool(false));
    }
    if let Ok(n) = raw.parse::<i64>() {
        return Some(TomlValue::Int(n));
    }
    if raw.starts_with('[') && raw.ends_with(']') {
        let inner = &raw[1..raw.len() - 1];
        let mut items = Vec::new();
        for part in split_top_level(inner) {
            match parse_toml_value(part.trim()) {
                Some(TomlValue::Str(s)) => items.push(s),
                _ => return None,
            }
        }
        return Some(TomlValue::Array(items));
    }
    None
}

fn split_top_level(inner: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for c in inner.chars() {
        if escaped {
            current.push(c);
            escaped = false;
            continue;
        }
        match c {
            '\\' if in_string => {
                current.push(c);
                escaped = true;
            }
            '"' => {
                in_string = !in_string;
                current.push(c);
            }
            ',' if !in_string => {
                parts.push(current.clone());
                current.clear();
            }
            _ => current.push(c),
        }
    }
    if !current.trim().is_empty() {
        parts.push(current);
    }
    parts
}

fn unescape_basic(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Parse TOML text into (root table, named tables, array tables).
/// Array tables keep their order; nested tables (`[[widget.setting]]`)
/// are recorded under their full dotted name.
fn parse_toml(
    text: &str,
) -> (
    TomlTable,
    BTreeMap<String, TomlTable>,
    Vec<(String, TomlTable)>,
) {
    let mut root = TomlTable::new();
    let mut tables: BTreeMap<String, TomlTable> = BTreeMap::new();
    let mut arrays: Vec<(String, TomlTable)> = Vec::new();
    // Multi-line arrays: join continuation lines until brackets close.
    let mut lines: Vec<String> = Vec::new();
    let mut pending = String::new();
    for line in text.lines() {
        if pending.is_empty() {
            pending = line.to_string();
        } else {
            pending.push(' ');
            pending.push_str(line.trim());
        }
        let opens = pending.matches('[').count();
        let closes = pending.matches(']').count();
        let is_header = pending.trim_start().starts_with('[');
        if is_header || opens <= closes {
            lines.push(pending.clone());
            pending.clear();
        }
    }
    if !pending.trim().is_empty() {
        lines.push(pending);
    }

    enum Current {
        Root,
        Table(String),
        Array(usize),
    }
    let mut current = Current::Root;
    for line in &lines {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("[[") {
            if let Some(name) = rest.strip_suffix("]]") {
                arrays.push((name.trim().to_string(), TomlTable::new()));
                current = Current::Array(arrays.len() - 1);
                continue;
            }
        }
        if let Some(rest) = line.strip_prefix('[') {
            if let Some(name) = rest.strip_suffix(']') {
                let name = name.trim().trim_matches('"').to_string();
                tables.entry(name.clone()).or_default();
                current = Current::Table(name);
                continue;
            }
        }
        let Some(eq) = line.find('=') else { continue };
        let key = line[..eq].trim().trim_matches('"').to_string();
        let Some(value) = parse_toml_value(&line[eq + 1..]) else {
            continue;
        };
        match &current {
            Current::Root => {
                root.insert(key, value);
            }
            Current::Table(name) => {
                if let Some(table) = tables.get_mut(name) {
                    table.insert(key, value);
                }
            }
            Current::Array(index) => {
                arrays[*index].1.insert(key, value);
            }
        }
    }
    (root, tables, arrays)
}

fn toml_str(table: &TomlTable, key: &str) -> Option<String> {
    match table.get(key) {
        Some(TomlValue::Str(s)) if !s.trim().is_empty() => Some(s.clone()),
        _ => None,
    }
}

fn toml_int(table: &TomlTable, key: &str) -> Option<i64> {
    match table.get(key) {
        Some(TomlValue::Int(n)) => Some(*n),
        _ => None,
    }
}

fn toml_array(table: &TomlTable, key: &str) -> Vec<String> {
    match table.get(key) {
        Some(TomlValue::Array(items)) => items.clone(),
        Some(TomlValue::Str(s)) => vec![s.clone()],
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Catalog reading (offline, read-only)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourcePlugin {
    /// Upstream id `author/name` when declared.
    pub id: String,
    /// Namespaced `author.name` id used by Studio installs/lockfiles.
    pub namespace_id: String,
    pub name: String,
    pub version: Option<String>,
    pub author: Option<String>,
    /// Per-plugin license from its own manifest; `None` = unknown,
    /// never defaulted.
    pub license: Option<String>,
    pub description: Option<String>,
    pub plugin_api: Option<i64>,
    pub tags: Vec<String>,
    /// Declared dependencies from `plugin.toml` (metadata; upstream
    /// does not block enabling on them, Studio shows them).
    pub dependencies: Vec<String>,
    /// Plugin directory relative to the source root.
    pub path: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceCatalog {
    pub source_id: String,
    pub source_name: String,
    pub channel: String,
    /// Directory the catalog was read from (local checkout).
    pub root: String,
    /// Exact HEAD commit when the root is a git checkout.
    pub commit: Option<String>,
    pub branch: Option<String>,
    /// `catalog.toml`, `plugin-dirs` or `catalog.toml+plugin-dirs`.
    pub read_from: String,
    pub plugins: Vec<SourcePlugin>,
    pub warnings: Vec<String>,
}

fn plugin_from_table(table: &TomlTable, path: &str) -> Option<SourcePlugin> {
    let id = toml_str(table, "id")?;
    let (author_part, name_part) = match id.split_once('/') {
        Some((a, n)) => (a.to_string(), n.to_string()),
        None => (String::new(), id.clone()),
    };
    let author = toml_str(table, "author").or_else(|| {
        if author_part.is_empty() {
            None
        } else {
            Some(author_part.clone())
        }
    });
    let namespace = namespace_id(
        if author_part.is_empty() {
            author.as_deref().unwrap_or("unknown")
        } else {
            &author_part
        },
        &name_part,
    )?;
    let license = toml_str(table, "license");
    let mut warnings = Vec::new();
    if license.is_none() {
        warnings.push(
            "no license declared in plugin.toml — treated as unknown (upstream defaults it to MIT, but a default is not a grant)".into(),
        );
    }
    let version = toml_str(table, "version");
    if let Some(v) = &version {
        if !is_semver(v) {
            warnings.push(format!("version {v:?} is not MAJOR.MINOR.PATCH"));
        }
    }
    Some(SourcePlugin {
        name: toml_str(table, "name").unwrap_or_else(|| name_part.clone()),
        id,
        namespace_id: namespace,
        version,
        author,
        license,
        description: toml_str(table, "description"),
        plugin_api: toml_int(table, "plugin_api"),
        tags: toml_array(table, "tags"),
        dependencies: toml_array(table, "dependencies"),
        path: path.to_string(),
        warnings,
    })
}

/// Read a catalog from a local directory / git checkout. Offline and
/// read-only: reads `catalog.toml` when present and merges in every
/// `<dir>/plugin.toml` (the plugin's own manifest wins for license
/// and dependencies, because that is where they are declared).
pub fn read_source_catalog(
    source: &SourceDefinition,
    root: &Path,
) -> Result<SourceCatalog, ProjectError> {
    let issues = validate_source(source);
    if !issues.is_empty() {
        return Err(ProjectError {
            code: "SOURCE_INVALID",
            message: "source definition is invalid".into(),
            issues,
        });
    }
    if !root.is_dir() {
        return Err(ProjectError::new(
            "SOURCE_NOT_FETCHED",
            format!(
                "{} does not exist yet. Studio downloads nothing automatically — refresh the source explicitly first (that is the only network step).",
                root.display()
            ),
        ));
    }
    let mut warnings = Vec::new();
    let mut by_namespace: BTreeMap<String, SourcePlugin> = BTreeMap::new();
    let mut read_from: Vec<&str> = Vec::new();

    // 1) catalog.toml index, when present. Entry tables are read
    // tolerantly ([[plugin]] / [[plugins]] array tables or
    // [plugins.<id>] tables); unknown fields are ignored.
    let catalog_path = root.join(CATALOG_FILE);
    if catalog_path.is_file() {
        let metadata = fs::metadata(&catalog_path)
            .map_err(|e| ProjectError::new("IO_ERROR", format!("reading catalog: {e}")))?;
        if metadata.len() > MAX_CATALOG_BYTES {
            return Err(ProjectError::new(
                "SOURCE_CATALOG_TOO_LARGE",
                format!("catalog.toml exceeds the {MAX_CATALOG_BYTES} byte limit"),
            ));
        }
        let text = fs::read_to_string(&catalog_path)
            .map_err(|e| ProjectError::new("IO_ERROR", format!("reading catalog: {e}")))?;
        let (_root_table, tables, arrays) = parse_toml(&text);
        let mut entries = 0usize;
        for (name, table) in &arrays {
            if name == "plugin" || name == "plugins" {
                let path = toml_str(table, "path")
                    .or_else(|| toml_str(table, "dir"))
                    .or_else(|| {
                        toml_str(table, "id")
                            .and_then(|id| id.split('/').nth(1).map(str::to_string))
                    })
                    .unwrap_or_default();
                if let Some(plugin) = plugin_from_table(table, &path) {
                    by_namespace.insert(plugin.namespace_id.clone(), plugin);
                    entries += 1;
                }
            }
        }
        for (name, table) in &tables {
            if let Some(id) = name
                .strip_prefix("plugins.")
                .or_else(|| name.strip_prefix("plugin."))
            {
                let mut table = table.clone();
                table
                    .entry("id".into())
                    .or_insert_with(|| TomlValue::Str(id.trim_matches('"').to_string()));
                let path = toml_str(&table, "path").unwrap_or_default();
                if let Some(plugin) = plugin_from_table(&table, &path) {
                    by_namespace.insert(plugin.namespace_id.clone(), plugin);
                    entries += 1;
                }
            }
        }
        read_from.push("catalog.toml");
        if entries == 0 {
            warnings.push(
                "catalog.toml was present but no plugin entries could be read from it; falling back to plugin directories".into(),
            );
        }
    }

    // 2) Plugin directories: <dir>/plugin.toml at depth 1 (and
    // <author>/<plugin>/plugin.toml at depth 2). The plugin's own
    // manifest is authoritative for license/dependencies.
    let mut found_dirs = 0usize;
    let mut scan_dir =
        |dir: &Path, relative: &str, by_namespace: &mut BTreeMap<String, SourcePlugin>| {
            let manifest_path = dir.join(PLUGIN_MANIFEST_FILE);
            if !manifest_path.is_file()
                || fs::symlink_metadata(&manifest_path)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false)
            {
                return;
            }
            let Ok(text) = fs::read_to_string(&manifest_path) else {
                return;
            };
            if text.len() as u64 > MAX_CATALOG_BYTES {
                return;
            }
            let (table, _tables, _arrays) = parse_toml(&text);
            if let Some(mut plugin) = plugin_from_table(&table, relative) {
                found_dirs += 1;
                if let Some(existing) = by_namespace.get(&plugin.namespace_id) {
                    // Keep catalog-only extras (tags) the manifest lacks.
                    if plugin.tags.is_empty() {
                        plugin.tags = existing.tags.clone();
                    }
                    if plugin.description.is_none() {
                        plugin.description = existing.description.clone();
                    }
                }
                by_namespace.insert(plugin.namespace_id.clone(), plugin);
            }
        };
    let mut top: Vec<PathBuf> = fs::read_dir(root)
        .map_err(|e| ProjectError::new("IO_ERROR", format!("reading {}: {e}", root.display())))?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false) && e.file_name() != ".git")
        .map(|e| e.path())
        .collect();
    top.sort();
    for dir in &top {
        let relative = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        scan_dir(dir, &relative, &mut by_namespace);
        // Depth 2 for author/plugin layouts, only when depth 1 had
        // no manifest (avoids descending into a plugin's payload).
        if !dir.join(PLUGIN_MANIFEST_FILE).is_file() {
            if let Ok(entries) = fs::read_dir(dir) {
                let mut children: Vec<PathBuf> = entries
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                    .map(|e| e.path())
                    .collect();
                children.sort();
                for child in children {
                    let child_relative = format!(
                        "{}/{}",
                        relative,
                        child
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default()
                    );
                    scan_dir(&child, &child_relative, &mut by_namespace);
                }
            }
        }
    }
    if found_dirs > 0 {
        read_from.push("plugin-dirs");
    }
    if by_namespace.is_empty() {
        warnings.push(
            "no plugins found: expected a catalog.toml index and/or plugin directories with plugin.toml".into(),
        );
    }

    let (commit, branch) = git_head(root);
    if commit.is_none() {
        warnings.push(
            "source root is not a git checkout (or git is unavailable): exact-commit pinning is unavailable for this catalog".into(),
        );
    }

    Ok(SourceCatalog {
        source_id: source.id.clone(),
        source_name: source.name.clone(),
        channel: source.channel.clone(),
        root: root.display().to_string(),
        commit,
        branch,
        read_from: if read_from.is_empty() {
            "none".into()
        } else {
            read_from.join("+")
        },
        plugins: by_namespace.into_values().collect(),
        warnings,
    })
}

/// HEAD commit + branch of a local git checkout, read-only and
/// offline. Falls back to parsing `.git/HEAD` when the git binary
/// is unavailable.
fn git_head(root: &Path) -> (Option<String>, Option<String>) {
    if !root.join(".git").exists() {
        return (None, None);
    }
    let run = |args: &[&str]| -> Option<String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null())
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    };
    let commit = run(&["rev-parse", "HEAD"]).filter(|c| is_commit_hash(c));
    let branch = run(&["symbolic-ref", "--short", "-q", "HEAD"]);
    if commit.is_some() {
        return (commit, branch);
    }
    // Fallback: parse .git/HEAD + loose ref (no packed-refs).
    let git_dir = root.join(".git");
    let head = fs::read_to_string(git_dir.join("HEAD")).ok();
    match head.as_deref().map(str::trim) {
        Some(text) if is_commit_hash(text) => (Some(text.to_string()), None),
        Some(text) => {
            if let Some(reference) = text.strip_prefix("ref: ") {
                let branch = reference.strip_prefix("refs/heads/").map(str::to_string);
                let commit = fs::read_to_string(git_dir.join(reference))
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|c| is_commit_hash(c));
                (commit, branch)
            } else {
                (None, None)
            }
        }
        None => (None, None),
    }
}

// ---------------------------------------------------------------------------
// Refresh: the only network operation, explicit approval required
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRefreshReport {
    pub source_id: String,
    pub root: String,
    pub commit: Option<String>,
    pub branch: Option<String>,
    pub plugin_count: usize,
    pub network_used: bool,
    pub warnings: Vec<String>,
}

fn run_git(args: &[&std::ffi::OsStr], what: &str) -> Result<(), ProjectError> {
    let mut child = Command::new("git")
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            ProjectError::new(
                "SOURCE_GIT_UNAVAILABLE",
                format!("cannot run git for {what}: {e}"),
            )
        })?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return Ok(());
                }
                let mut stderr = String::new();
                if let Some(mut pipe) = child.stderr.take() {
                    use std::io::Read;
                    let _ = pipe.read_to_string(&mut stderr);
                }
                let detail: String = stderr.trim().chars().take(400).collect();
                return Err(ProjectError::new(
                    "SOURCE_REFRESH_FAILED",
                    format!("git {what} failed ({status}): {detail}"),
                ));
            }
            Ok(None) => {
                if started.elapsed() > GIT_TIMEOUT {
                    let _ = child.kill();
                    return Err(ProjectError::new(
                        "SOURCE_REFRESH_TIMEOUT",
                        format!(
                            "git {what} exceeded {}s and was stopped",
                            GIT_TIMEOUT.as_secs()
                        ),
                    ));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => {
                return Err(ProjectError::new(
                    "SOURCE_REFRESH_FAILED",
                    format!("git {what}: {e}"),
                ))
            }
        }
    }
}

/// Refresh a source into `cache_root/<source-id>`. This is the only
/// network operation in the package manager and it refuses to run
/// without `approve_network` (the UI's explicit user action).
/// Local-directory sources never touch the network.
pub fn refresh_source(
    source: &SourceDefinition,
    cache_root: &Path,
    approve_network: bool,
) -> Result<SourceRefreshReport, ProjectError> {
    let issues = validate_source(source);
    if !issues.is_empty() {
        return Err(ProjectError {
            code: "SOURCE_INVALID",
            message: "source definition is invalid".into(),
            issues,
        });
    }
    if source.kind == "local-directory" {
        let root = PathBuf::from(&source.location);
        let catalog = read_source_catalog(source, &root)?;
        return Ok(SourceRefreshReport {
            source_id: source.id.clone(),
            root: catalog.root,
            commit: catalog.commit,
            branch: catalog.branch,
            plugin_count: catalog.plugins.len(),
            network_used: false,
            warnings: catalog.warnings,
        });
    }
    if !approve_network {
        return Err(ProjectError::new(
            "SOURCE_NETWORK_NOT_APPROVED",
            "refreshing a git source downloads from the network; it runs only on your explicit action in the UI. Nothing was fetched.",
        ));
    }
    let root = cache_root.join(&source.id);
    let network_used = true;
    if root.join(".git").exists() {
        // Update in place: fetch + fast-forward only. A diverged or
        // dirty checkout is reported by git, never force-reset.
        run_git(
            &[
                "-C".as_ref(),
                root.as_os_str(),
                "fetch".as_ref(),
                "--depth".as_ref(),
                "1".as_ref(),
                "origin".as_ref(),
            ],
            "fetch",
        )?;
        run_git(
            &[
                "-C".as_ref(),
                root.as_os_str(),
                "merge".as_ref(),
                "--ff-only".as_ref(),
                "FETCH_HEAD".as_ref(),
            ],
            "merge --ff-only",
        )?;
    } else {
        if let Some(parent) = root.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                ProjectError::new("IO_ERROR", format!("creating {}: {e}", parent.display()))
            })?;
        }
        run_git(
            &[
                "clone".as_ref(),
                "--depth".as_ref(),
                "1".as_ref(),
                "--".as_ref(),
                source.location.as_str().as_ref(),
                root.as_os_str(),
            ],
            "clone",
        )?;
    }
    let catalog = read_source_catalog(source, &root)?;
    Ok(SourceRefreshReport {
        source_id: source.id.clone(),
        root: catalog.root,
        commit: catalog.commit,
        branch: catalog.branch,
        plugin_count: catalog.plugins.len(),
        network_used,
        warnings: catalog.warnings,
    })
}

// ---------------------------------------------------------------------------
// Lockfile (K2)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockComponent {
    /// Namespaced `author.name` id.
    pub namespace_id: String,
    /// `plugin`, `theme`, `widget` or `package`.
    pub kind: String,
    pub version: Option<String>,
    pub license: Option<String>,
    pub source_id: String,
    pub source_location: String,
    /// Exact source commit this component is pinned to.
    pub commit: String,
    /// Component path inside the source, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageLockfile {
    pub format: String,
    pub format_version: String,
    /// `stable` or `rolling`.
    pub channel: String,
    pub components: Vec<LockComponent>,
}

impl PackageLockfile {
    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        let mut err = |path: &str, message: String| {
            errors.push(ValidationError::new(path, message));
        };
        if self.format != LOCKFILE_FORMAT {
            err("lockfile.format", format!("must be {LOCKFILE_FORMAT:?}"));
        }
        if self.format_version != LOCKFILE_VERSION {
            err(
                "lockfile.formatVersion",
                format!("unsupported lockfile version {:?}", self.format_version),
            );
        }
        if self.channel != "stable" && self.channel != "rolling" {
            err(
                "lockfile.channel",
                format!("must be stable or rolling, got {:?}", self.channel),
            );
        }
        let mut seen = std::collections::BTreeSet::new();
        for (i, component) in self.components.iter().enumerate() {
            if !is_namespace_id(&component.namespace_id) {
                err(
                    &format!("lockfile.components[{i}].namespaceId"),
                    format!(
                        "must be a namespaced author.name id, got {:?}",
                        component.namespace_id
                    ),
                );
            }
            if !seen.insert(component.namespace_id.clone()) {
                err(
                    &format!("lockfile.components[{i}].namespaceId"),
                    format!("duplicate component {:?}", component.namespace_id),
                );
            }
            if !is_commit_hash(&component.commit) {
                err(
                    &format!("lockfile.components[{i}].commit"),
                    "must be an exact 40/64-char hex commit hash; a lockfile never pins a branch name".into(),
                );
            }
            if component.source_id.trim().is_empty() || component.source_location.trim().is_empty()
            {
                err(
                    &format!("lockfile.components[{i}].sourceId"),
                    "source id and location are required".into(),
                );
            }
            if let Some(path) = &component.path {
                if !is_safe_relative_path(path) {
                    err(
                        &format!("lockfile.components[{i}].path"),
                        format!("must be a safe relative path, got {path:?}"),
                    );
                }
            }
        }
        errors
    }
}

/// Build a lockfile pinning the selected catalog plugins to the
/// catalog's exact HEAD commit.
pub fn build_lockfile(
    source: &SourceDefinition,
    catalog: &SourceCatalog,
    namespace_ids: &[String],
    channel: &str,
) -> Result<PackageLockfile, ProjectError> {
    let commit = catalog.commit.clone().ok_or_else(|| {
        ProjectError::new(
            "LOCKFILE_NO_COMMIT",
            "the catalog was not read from a git checkout, so there is no exact commit to pin; refresh the source first",
        )
    })?;
    let mut components = Vec::new();
    for namespace_id in namespace_ids {
        let plugin = catalog
            .plugins
            .iter()
            .find(|p| &p.namespace_id == namespace_id)
            .ok_or_else(|| {
                ProjectError::new(
                    "LOCKFILE_COMPONENT_UNKNOWN",
                    format!("component {namespace_id:?} is not in this catalog"),
                )
            })?;
        components.push(LockComponent {
            namespace_id: plugin.namespace_id.clone(),
            kind: "plugin".into(),
            version: plugin.version.clone(),
            license: plugin.license.clone(),
            source_id: source.id.clone(),
            source_location: source.location.clone(),
            commit: commit.clone(),
            path: Some(plugin.path.clone()),
            dependencies: plugin.dependencies.clone(),
        });
    }
    components.sort_by(|a, b| a.namespace_id.cmp(&b.namespace_id));
    let lockfile = PackageLockfile {
        format: LOCKFILE_FORMAT.into(),
        format_version: LOCKFILE_VERSION.into(),
        channel: channel.to_string(),
        components,
    };
    let issues = lockfile.validate();
    if !issues.is_empty() {
        return Err(ProjectError {
            code: "LOCKFILE_INVALID",
            message: "generated lockfile failed validation".into(),
            issues,
        });
    }
    Ok(lockfile)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LockfileCheckEntry {
    pub namespace_id: String,
    /// `pinned`, `update-available`, `missing-from-catalog` or
    /// `license-changed`.
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LockfileCheck {
    pub channel: String,
    pub catalog_commit: Option<String>,
    pub entries: Vec<LockfileCheckEntry>,
    pub warnings: Vec<String>,
}

/// Compare a lockfile against a freshly read catalog (offline).
/// `stable` reports updates without offering to move; `rolling`
/// reports the same facts — moving is always an explicit install.
pub fn check_lockfile(lockfile: &PackageLockfile, catalog: &SourceCatalog) -> LockfileCheck {
    let mut entries = Vec::new();
    for component in &lockfile.components {
        let plugin = catalog
            .plugins
            .iter()
            .find(|p| p.namespace_id == component.namespace_id);
        let entry = match plugin {
            None => LockfileCheckEntry {
                namespace_id: component.namespace_id.clone(),
                status: "missing-from-catalog".into(),
                detail: format!(
                    "pinned at {} but no longer present in source {}",
                    &component.commit[..12.min(component.commit.len())],
                    catalog.source_id
                ),
            },
            Some(plugin) if plugin.license != component.license => LockfileCheckEntry {
                namespace_id: component.namespace_id.clone(),
                status: "license-changed".into(),
                detail: format!(
                    "license changed from {:?} (locked) to {:?} (catalog) — review before updating",
                    component.license, plugin.license
                ),
            },
            Some(plugin) => {
                let same_commit = catalog.commit.as_deref() == Some(component.commit.as_str());
                let same_version = plugin.version == component.version;
                if same_commit && same_version {
                    LockfileCheckEntry {
                        namespace_id: component.namespace_id.clone(),
                        status: "pinned".into(),
                        detail: format!(
                            "catalog is at the locked commit {}",
                            &component.commit[..12.min(component.commit.len())]
                        ),
                    }
                } else {
                    LockfileCheckEntry {
                        namespace_id: component.namespace_id.clone(),
                        status: "update-available".into(),
                        detail: format!(
                            "locked {:?} at {}, catalog has {:?} at {} (channel: {}; updating is an explicit install, never automatic)",
                            component.version,
                            &component.commit[..12.min(component.commit.len())],
                            plugin.version,
                            catalog
                                .commit
                                .as_deref()
                                .map(|c| &c[..12.min(c.len())])
                                .unwrap_or("unknown"),
                            lockfile.channel
                        ),
                    }
                }
            }
        };
        entries.push(entry);
    }
    LockfileCheck {
        channel: lockfile.channel.clone(),
        catalog_commit: catalog.commit.clone(),
        entries,
        warnings: catalog.warnings.clone(),
    }
}

// ---------------------------------------------------------------------------
// Component install: explicit plan/apply into the Studio library
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentInstallPlan {
    pub source_id: String,
    pub source_root: String,
    pub commit: Option<String>,
    pub channel: String,
    pub plugin: SourcePlugin,
    pub trust_level: String,
    pub install_root: String,
    pub install_dir: String,
    /// `installed` or `try` (staging area for try-then-promote).
    pub state: String,
    pub files: Vec<ComponentFilePlan>,
    pub needs_overwrite_approval: bool,
    pub trust: TrustAssessment,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentFilePlan {
    pub path: String,
    /// `create`, `replace` or `unchanged`.
    pub action: String,
    pub sha256: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub existing_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentInstallReport {
    pub install_dir: String,
    pub namespace_id: String,
    pub state: String,
    pub trust_level: String,
    pub written: Vec<String>,
    pub unchanged: Vec<String>,
    pub record_path: String,
    pub transaction_id: Option<String>,
    pub backup_dir: Option<String>,
    pub lock_component: LockComponent,
}

fn collect_component_files(plugin_dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, ProjectError> {
    fn walk(
        root: &Path,
        dir: &Path,
        out: &mut BTreeMap<String, Vec<u8>>,
        total: &mut u64,
    ) -> Result<(), ProjectError> {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)
            .map_err(|e| ProjectError::new("IO_ERROR", format!("reading {}: {e}", dir.display())))?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .collect();
        entries.sort();
        for path in entries {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if name == ".git" {
                continue;
            }
            let metadata = fs::symlink_metadata(&path)
                .map_err(|e| ProjectError::new("IO_ERROR", format!("{}: {e}", path.display())))?;
            if metadata.file_type().is_symlink() {
                return Err(ProjectError::new(
                    "COMPONENT_SYMLINK_REFUSED",
                    format!("refusing to install symlinked path {}", path.display()),
                ));
            }
            if metadata.is_dir() {
                walk(root, &path, out, total)?;
                continue;
            }
            if !metadata.is_file() {
                continue;
            }
            if metadata.len() > MAX_COMPONENT_FILE_BYTES {
                return Err(ProjectError::new(
                    "COMPONENT_TOO_LARGE",
                    format!("{} exceeds the per-file limit", path.display()),
                ));
            }
            *total += metadata.len();
            if *total > MAX_COMPONENT_TOTAL_BYTES {
                return Err(ProjectError::new(
                    "COMPONENT_TOO_LARGE",
                    "component exceeds the total size limit",
                ));
            }
            let relative = path
                .strip_prefix(root)
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            if !is_safe_relative_path(&relative) {
                return Err(ProjectError::new(
                    "COMPONENT_PATH_UNSAFE",
                    format!("unsafe component path {relative:?}"),
                ));
            }
            let bytes = fs::read(&path).map_err(|e| {
                ProjectError::new("IO_ERROR", format!("reading {}: {e}", path.display()))
            })?;
            out.insert(relative, bytes);
            if out.len() > MAX_COMPONENT_FILES {
                return Err(ProjectError::new(
                    "COMPONENT_TOO_LARGE",
                    format!("component has more than {MAX_COMPONENT_FILES} files"),
                ));
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    let mut total = 0u64;
    walk(plugin_dir, plugin_dir, &mut out, &mut total)?;
    if out.is_empty() {
        return Err(ProjectError::new(
            "COMPONENT_EMPTY",
            "plugin directory contains no installable files",
        ));
    }
    Ok(out)
}

fn current_hash(path: &Path) -> Result<Option<String>, ProjectError> {
    if path.is_file() {
        if fs::symlink_metadata(path)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err(ProjectError::new(
                "COMPONENT_DEST_INVALID",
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
            "COMPONENT_DEST_INVALID",
            format!("{} exists and is not a regular file", path.display()),
        ))
    } else {
        Ok(None)
    }
}

fn install_dir_for(root: &Path, namespace_id: &str, version: &str, state: &str) -> PathBuf {
    if state == "try" {
        root.join(".try").join(namespace_id).join(version)
    } else {
        root.join(namespace_id).join(version)
    }
}

/// Plan installing one catalog plugin into the Studio library at
/// `install_root`. Planning writes nothing and executes nothing.
/// `try-then-promote` plans into the `.try` staging area.
pub fn plan_component_install(
    source: &SourceDefinition,
    catalog: &SourceCatalog,
    namespace_id: &str,
    install_root: &Path,
    trust_level: &str,
) -> Result<ComponentInstallPlan, ProjectError> {
    let plugin = catalog
        .plugins
        .iter()
        .find(|p| p.namespace_id == namespace_id)
        .cloned()
        .ok_or_else(|| {
            ProjectError::new(
                "COMPONENT_UNKNOWN",
                format!("component {namespace_id:?} is not in this catalog"),
            )
        })?;
    let source_root = PathBuf::from(&catalog.root);
    if plugin.path.is_empty() || !is_safe_relative_path(&plugin.path) {
        return Err(ProjectError::new(
            "COMPONENT_PATH_UNSAFE",
            format!(
                "catalog entry for {} has no safe plugin directory path; install needs a local checkout of the source",
                plugin.id
            ),
        ));
    }
    let plugin_dir = resolve_inside(&source_root, &plugin.path)?;
    if !plugin_dir.is_dir() {
        return Err(ProjectError::new(
            "COMPONENT_NOT_FOUND",
            format!(
                "plugin directory {} does not exist in the local source checkout",
                plugin_dir.display()
            ),
        ));
    }
    let payload = collect_component_files(&plugin_dir)?;
    let paths: Vec<String> = payload.keys().cloned().collect();
    let trust_level = validate_trust_level(trust_level, &paths)?;
    let trust = assess_trust(&paths, plugin.license.as_deref());
    let version = plugin.version.clone().unwrap_or_else(|| "0.0.0".into());
    let state = if trust_level == "try-then-promote" {
        "try"
    } else {
        "installed"
    };
    let install_dir = install_dir_for(install_root, &plugin.namespace_id, &version, state);
    let mut files = Vec::new();
    for (path, bytes) in &payload {
        let existing = current_hash(&install_dir.join(path))?;
        let hash = sha256_hex(bytes);
        let action = match &existing {
            None => "create",
            Some(h) if *h == hash => "unchanged",
            Some(_) => "replace",
        };
        files.push(ComponentFilePlan {
            path: path.clone(),
            action: action.into(),
            sha256: hash,
            size: bytes.len() as u64,
            existing_sha256: existing,
        });
    }
    let needs_overwrite_approval = files.iter().any(|f| f.action == "replace");
    let mut warnings = plugin.warnings.clone();
    warnings.extend(trust.warnings.clone());
    if !plugin.dependencies.is_empty() {
        warnings.push(format!(
            "declared dependencies (metadata only upstream; Studio does not install them): {}",
            plugin.dependencies.join(", ")
        ));
    }
    warnings.push(
        "installing copies files into your Studio library only. Studio never enables the plugin in Noctalia and never executes its code — enabling is your explicit step in Noctalia.".into(),
    );
    if catalog.commit.is_none() {
        warnings.push(
            "source has no exact commit (not a git checkout): this install cannot be pinned in a lockfile".into(),
        );
    }
    Ok(ComponentInstallPlan {
        source_id: source.id.clone(),
        source_root: catalog.root.clone(),
        commit: catalog.commit.clone(),
        channel: source.channel.clone(),
        plugin,
        trust_level,
        install_root: install_root.display().to_string(),
        install_dir: install_dir.display().to_string(),
        state: state.into(),
        files,
        needs_overwrite_approval,
        trust,
        warnings,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ComponentRecord {
    format: String,
    namespace_id: String,
    plugin_id: String,
    version: String,
    license: Option<String>,
    source_id: String,
    commit: Option<String>,
    channel: String,
    trust_level: String,
    state: String,
    files: Vec<PackageFileEntry>,
}

/// Apply a component install plan. `native` requires
/// `acknowledge_unsandboxed` (the UI checkbox next to the warning);
/// replacing files requires `approve_overwrite`. The source files
/// are re-read and re-hashed, so a changed checkout makes the plan
/// stale instead of installing something other than what was shown.
pub fn apply_component_install(
    plan: &ComponentInstallPlan,
    approve_overwrite: bool,
    acknowledge_unsandboxed: bool,
) -> Result<ComponentInstallReport, ProjectError> {
    if plan.trust_level == "native" && plan.trust.has_code && !acknowledge_unsandboxed {
        return Err(ProjectError::new(
            "TRUST_ACKNOWLEDGEMENT_REQUIRED",
            "native install of code requires explicitly acknowledging that the plugin is trusted, unsandboxed code once enabled in Noctalia",
        ));
    }
    if plan.needs_overwrite_approval && !approve_overwrite {
        return Err(ProjectError::new(
            "COMPONENT_OVERWRITE_NOT_APPROVED",
            "existing installed files would be replaced; explicit approval is required",
        ));
    }
    let source_root = PathBuf::from(&plan.source_root);
    let plugin_dir = resolve_inside(&source_root, &plan.plugin.path)?;
    let payload = collect_component_files(&plugin_dir)?;
    if payload.len() != plan.files.len()
        || plan.files.iter().any(|f| {
            payload
                .get(&f.path)
                .map(|b| sha256_hex(b) != f.sha256)
                .unwrap_or(true)
        })
    {
        return Err(ProjectError::new(
            "COMPONENT_PLAN_STALE",
            "the source checkout changed since the install plan was made; plan again",
        ));
    }
    let install_dir = PathBuf::from(&plan.install_dir);
    for file in &plan.files {
        if current_hash(&install_dir.join(&file.path))? != file.existing_sha256 {
            return Err(ProjectError::new(
                "COMPONENT_PLAN_STALE",
                format!("{} changed since planning; plan again", file.path),
            ));
        }
    }
    write_component(&install_dir, &payload, plan, &plan.state, &plan.trust_level)
}

fn write_component(
    install_dir: &Path,
    payload: &BTreeMap<String, Vec<u8>>,
    plan: &ComponentInstallPlan,
    state: &str,
    trust_level: &str,
) -> Result<ComponentInstallReport, ProjectError> {
    fs::create_dir_all(install_dir).map_err(|e| {
        ProjectError::new(
            "IO_ERROR",
            format!("creating {}: {e}", install_dir.display()),
        )
    })?;
    let mut entries = Vec::new();
    let mut written = Vec::new();
    let mut unchanged = Vec::new();
    for (path, bytes) in payload {
        let hash = sha256_hex(bytes);
        let existing = current_hash(&install_dir.join(path))?;
        if existing.as_deref() == Some(hash.as_str()) {
            unchanged.push(path.clone());
        } else {
            entries.push(TransactionEntry {
                path: path.clone(),
                existed_before: existing.is_some(),
                before_hash: existing,
                after_hash: Some(hash),
            });
            written.push(path.clone());
        }
    }
    let transaction = if entries.is_empty() {
        None
    } else {
        Some(Transaction::begin(
            install_dir,
            "component-install",
            entries,
        )?)
    };
    let write_all = |written: &[String]| -> Result<(), ProjectError> {
        for path in written {
            let bytes = &payload[path];
            let dest = resolve_inside(install_dir, path)?;
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| {
                    ProjectError::new("IO_ERROR", format!("creating {}: {e}", parent.display()))
                })?;
            }
            let dest = resolve_inside(install_dir, path)?;
            atomic_write_bytes(&dest, bytes)?;
        }
        Ok(())
    };
    if let Err(error) = write_all(&written) {
        if let Some(tx) = &transaction {
            let _ = tx.rollback();
        }
        return Err(error);
    }
    let version = plan
        .plugin
        .version
        .clone()
        .unwrap_or_else(|| "0.0.0".into());
    let record = ComponentRecord {
        format: "scarlix.component-record".into(),
        namespace_id: plan.plugin.namespace_id.clone(),
        plugin_id: plan.plugin.id.clone(),
        version: version.clone(),
        license: plan.plugin.license.clone(),
        source_id: plan.source_id.clone(),
        commit: plan.commit.clone(),
        channel: plan.channel.clone(),
        trust_level: trust_level.to_string(),
        state: state.to_string(),
        files: payload
            .iter()
            .map(|(path, bytes)| PackageFileEntry {
                path: path.clone(),
                sha256: sha256_hex(bytes),
                size: bytes.len() as u64,
            })
            .collect(),
    };
    let mut record_json = serde_json::to_string_pretty(&record)
        .map_err(|e| ProjectError::new("COMPONENT_INVALID", format!("record: {e}")))?;
    record_json.push('\n');
    let record_path = install_dir.join(COMPONENT_RECORD_FILE);
    atomic_write_bytes(&record_path, record_json.as_bytes())?;
    let (transaction_id, backup_dir) = match &transaction {
        Some(tx) => {
            tx.commit()?;
            (
                Some(tx.id.clone()),
                Some(tx.backup_dir.display().to_string()),
            )
        }
        None => (None, None),
    };
    Ok(ComponentInstallReport {
        install_dir: install_dir.display().to_string(),
        namespace_id: plan.plugin.namespace_id.clone(),
        state: state.to_string(),
        trust_level: trust_level.to_string(),
        written,
        unchanged,
        record_path: record_path.display().to_string(),
        transaction_id,
        backup_dir,
        lock_component: LockComponent {
            namespace_id: plan.plugin.namespace_id.clone(),
            kind: "plugin".into(),
            version: plan.plugin.version.clone(),
            license: plan.plugin.license.clone(),
            source_id: plan.source_id.clone(),
            source_location: plan.source_root.clone(),
            commit: plan.commit.clone().unwrap_or_default(),
            path: Some(plan.plugin.path.clone()),
            dependencies: plan.plugin.dependencies.clone(),
        },
    })
}

fn read_component_record(install_dir: &Path) -> Result<ComponentRecord, ProjectError> {
    let text = fs::read_to_string(install_dir.join(COMPONENT_RECORD_FILE)).map_err(|_| {
        ProjectError::new(
            "COMPONENT_NOT_INSTALLED",
            format!(
                "no component record in {}; nothing was installed there by Studio",
                install_dir.display()
            ),
        )
    })?;
    serde_json::from_str(&text).map_err(|e| {
        ProjectError::new(
            "COMPONENT_INVALID",
            format!("component record is not valid JSON ({e})"),
        )
    })
}

/// Promote a try-staged component into the library. Promotion is
/// the moment trust is granted, so code components need the same
/// unsandboxed acknowledgement as a native install. The try copy
/// is removed afterwards (recorded files only).
pub fn promote_component(
    install_root: &Path,
    namespace_id: &str,
    version: &str,
    approve_overwrite: bool,
    acknowledge_unsandboxed: bool,
) -> Result<ComponentInstallReport, ProjectError> {
    if !is_namespace_id(namespace_id) || !is_semver(version) {
        return Err(ProjectError::new(
            "COMPONENT_INVALID",
            "namespace id must be author.name and version must be semver",
        ));
    }
    let try_dir = install_dir_for(install_root, namespace_id, version, "try");
    let record = read_component_record(&try_dir)?;
    if record.state != "try" {
        return Err(ProjectError::new(
            "COMPONENT_NOT_STAGED",
            "component is not in the try staging area",
        ));
    }
    let paths: Vec<String> = record.files.iter().map(|f| f.path.clone()).collect();
    let trust = assess_trust(&paths, record.license.as_deref());
    if trust.has_code && !acknowledge_unsandboxed {
        return Err(ProjectError::new(
            "TRUST_ACKNOWLEDGEMENT_REQUIRED",
            "promoting code requires explicitly acknowledging that the plugin is trusted, unsandboxed code once enabled in Noctalia",
        ));
    }
    // Re-read and re-verify the staged payload against its record.
    let mut payload = BTreeMap::new();
    for file in &record.files {
        let bytes = fs::read(try_dir.join(&file.path)).map_err(|e| {
            ProjectError::new("IO_ERROR", format!("reading staged {}: {e}", file.path))
        })?;
        if sha256_hex(&bytes) != file.sha256 {
            return Err(ProjectError::new(
                "COMPONENT_PLAN_STALE",
                format!(
                    "staged file {} changed since staging; discard and stage again",
                    file.path
                ),
            ));
        }
        payload.insert(file.path.clone(), bytes);
    }
    let install_dir = install_dir_for(install_root, namespace_id, version, "installed");
    let needs_overwrite = payload.iter().any(|(path, bytes)| {
        current_hash(&install_dir.join(path))
            .map(|h| h.is_some() && h.as_deref() != Some(sha256_hex(bytes).as_str()))
            .unwrap_or(false)
    });
    if needs_overwrite && !approve_overwrite {
        return Err(ProjectError::new(
            "COMPONENT_OVERWRITE_NOT_APPROVED",
            "promoting would replace existing installed files; explicit approval is required",
        ));
    }
    let plan = ComponentInstallPlan {
        source_id: record.source_id.clone(),
        source_root: try_dir.display().to_string(),
        commit: record.commit.clone(),
        channel: record.channel.clone(),
        plugin: SourcePlugin {
            id: record.plugin_id.clone(),
            namespace_id: record.namespace_id.clone(),
            name: record.namespace_id.clone(),
            version: Some(record.version.clone()),
            author: None,
            license: record.license.clone(),
            description: None,
            plugin_api: None,
            tags: Vec::new(),
            dependencies: Vec::new(),
            path: String::new(),
            warnings: Vec::new(),
        },
        trust_level: "native".into(),
        install_root: install_root.display().to_string(),
        install_dir: install_dir.display().to_string(),
        state: "installed".into(),
        files: Vec::new(),
        needs_overwrite_approval: needs_overwrite,
        trust,
        warnings: Vec::new(),
    };
    let report = write_component(&install_dir, &payload, &plan, "installed", "native")?;
    // Remove the staged copy (recorded files + record only).
    discard_component(install_root, namespace_id, version, true)?;
    Ok(report)
}

/// Discard a try-staged component, deleting only recorded files.
/// Modified staged files need `approve_modified`.
pub fn discard_component(
    install_root: &Path,
    namespace_id: &str,
    version: &str,
    approve_modified: bool,
) -> Result<Vec<String>, ProjectError> {
    if !is_namespace_id(namespace_id) || !is_semver(version) {
        return Err(ProjectError::new(
            "COMPONENT_INVALID",
            "namespace id must be author.name and version must be semver",
        ));
    }
    let try_dir = install_dir_for(install_root, namespace_id, version, "try");
    let record = read_component_record(&try_dir)?;
    let modified: Vec<String> = record
        .files
        .iter()
        .filter(|f| {
            current_hash(&try_dir.join(&f.path))
                .map(|h| h.is_some() && h.as_deref() != Some(f.sha256.as_str()))
                .unwrap_or(false)
        })
        .map(|f| f.path.clone())
        .collect();
    if !modified.is_empty() && !approve_modified {
        return Err(ProjectError::new(
            "COMPONENT_DISCARD_MODIFIED_NOT_APPROVED",
            format!(
                "staged files were modified since staging ({}); explicit approval is required to delete them",
                modified.join(", ")
            ),
        ));
    }
    let mut deleted = Vec::new();
    for file in &record.files {
        let dest = resolve_inside(&try_dir, &file.path)?;
        if dest.is_file() {
            fs::remove_file(&dest).map_err(|e| {
                ProjectError::new("IO_ERROR", format!("deleting {}: {e}", dest.display()))
            })?;
            deleted.push(file.path.clone());
        }
    }
    let record_path = try_dir.join(COMPONENT_RECORD_FILE);
    if record_path.is_file() {
        let _ = fs::remove_file(&record_path);
    }
    // Best-effort empty-directory cleanup up to the staging root.
    let mut dir = try_dir.clone();
    while dir != install_root.join(".try") && dir.starts_with(install_root) {
        if fs::remove_dir(&dir).is_err() {
            break;
        }
        match dir.parent() {
            Some(parent) => dir = parent.to_path_buf(),
            None => break,
        }
    }
    Ok(deleted)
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
                "scarlix-source-test-{label}-{}-{}",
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

    fn local_source(root: &Path) -> SourceDefinition {
        SourceDefinition {
            id: "fixture-source".into(),
            name: "Fixture Source".into(),
            kind: "local-directory".into(),
            location: root.display().to_string(),
            channel: "stable".into(),
            built_in: false,
            description: None,
        }
    }

    /// Fixture source: catalog.toml + two plugin dirs, one with a
    /// GPL license and dependencies, one without any license. A
    /// fake .git HEAD pins an exact commit without network or a
    /// real repository.
    fn make_fixture(root: &Path) -> String {
        let commit = "0123456789abcdef0123456789abcdef01234567".to_string();
        fs::create_dir_all(root.join(".git/refs/heads")).unwrap();
        fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(root.join(".git/refs/heads/main"), format!("{commit}\n")).unwrap();
        fs::write(
            root.join(CATALOG_FILE),
            "[[plugin]]\nid = \"alice/clock-widget\"\nname = \"Clock Widget\"\nversion = \"1.2.0\"\npath = \"clock-widget\"\ntags = [\"bar\", \"time\"]\n\n[[plugin]]\nid = \"bob/palette-pack\"\nname = \"Palette Pack\"\nversion = \"0.3.0\"\npath = \"palette-pack\"\n",
        )
        .unwrap();
        let clock = root.join("clock-widget");
        fs::create_dir_all(&clock).unwrap();
        fs::write(
            clock.join(PLUGIN_MANIFEST_FILE),
            "id = \"alice/clock-widget\"\nname = \"Clock Widget\"\nversion = \"1.2.0\"\nplugin_api = 19\nauthor = \"Alice\"\nlicense = \"GPL-3.0-only\"\ndescription = \"A clock.\"\ndependencies = [\"curl\", \"jq\"]\n\n[[widget]]\nid = \"clock\"\nentry = \"widget.luau\"\n",
        )
        .unwrap();
        fs::write(clock.join("widget.luau"), "-- clock\n").unwrap();
        fs::write(clock.join("README.md"), "# Clock\n").unwrap();
        let palette = root.join("palette-pack");
        fs::create_dir_all(&palette).unwrap();
        fs::write(
            palette.join(PLUGIN_MANIFEST_FILE),
            "id = \"bob/palette-pack\"\nname = \"Palette Pack\"\nversion = \"0.3.0\"\nplugin_api = 3\nauthor = \"Bob\"\n",
        )
        .unwrap();
        fs::write(palette.join("colors.json"), "{}\n").unwrap();
        commit
    }

    #[test]
    fn default_source_is_definition_only() {
        let sources = default_sources();
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].id, COMMUNITY_SOURCE_ID);
        assert!(sources[0].built_in);
        assert!(validate_source(&sources[0]).is_empty());
        // Reading its catalog before any explicit refresh fails
        // honestly instead of downloading.
        let tmp = TempDir::new("default");
        let err = read_source_catalog(&sources[0], &tmp.path().join("nope")).unwrap_err();
        assert_eq!(err.code, "SOURCE_NOT_FETCHED");
        // Refresh without network approval is refused.
        let err = refresh_source(&sources[0], tmp.path(), false).unwrap_err();
        assert_eq!(err.code, "SOURCE_NETWORK_NOT_APPROVED");
    }

    #[test]
    fn source_validation_rejects_credentials_and_transports() {
        let mut source = default_sources().remove(0);
        source.location = "https://user:secret@github.com/x/y".into();
        assert!(validate_source(&source)
            .iter()
            .any(|e| e.message.contains("credentials")));
        source.location = "git@github.com:x/y.git".into();
        assert!(!validate_source(&source).is_empty());
        source.location = "ext::sh -c evil".into();
        assert!(!validate_source(&source).is_empty());
        source.location = COMMUNITY_SOURCE_URL.into();
        source.channel = "nightly".into();
        assert!(!validate_source(&source).is_empty());
    }

    #[test]
    fn catalog_reads_offline_with_per_plugin_license() {
        let tmp = TempDir::new("catalog");
        let root = tmp.path().join("source");
        fs::create_dir_all(&root).unwrap();
        let commit = make_fixture(&root);
        let source = local_source(&root);
        let catalog = read_source_catalog(&source, &root).unwrap();
        assert_eq!(catalog.commit.as_deref(), Some(commit.as_str()));
        assert_eq!(catalog.branch.as_deref(), Some("main"));
        assert_eq!(catalog.plugins.len(), 2);

        let clock = &catalog.plugins[0];
        assert_eq!(clock.namespace_id, "alice.clock-widget");
        assert_eq!(clock.license.as_deref(), Some("GPL-3.0-only"));
        assert_eq!(clock.plugin_api, Some(19));
        assert_eq!(clock.dependencies, vec!["curl", "jq"]);
        assert_eq!(clock.tags, vec!["bar", "time"]);

        let palette = &catalog.plugins[1];
        assert_eq!(palette.namespace_id, "bob.palette-pack");
        // Missing license stays unknown — never defaulted to MIT.
        assert_eq!(palette.license, None);
        assert!(palette
            .warnings
            .iter()
            .any(|w| w.contains("no license declared")));
    }

    #[test]
    fn lockfile_pins_exact_commit_and_detects_updates() {
        let tmp = TempDir::new("lockfile");
        let root = tmp.path().join("source");
        fs::create_dir_all(&root).unwrap();
        let commit = make_fixture(&root);
        let source = local_source(&root);
        let catalog = read_source_catalog(&source, &root).unwrap();
        let lockfile = build_lockfile(
            &source,
            &catalog,
            &["alice.clock-widget".into(), "bob.palette-pack".into()],
            "stable",
        )
        .unwrap();
        assert_eq!(lockfile.channel, "stable");
        assert!(lockfile
            .components
            .iter()
            .all(|c| c.commit == commit && is_namespace_id(&c.namespace_id)));
        assert!(lockfile.validate().is_empty());

        let check = check_lockfile(&lockfile, &catalog);
        assert!(check.entries.iter().all(|e| e.status == "pinned"));

        // Source moves: new commit + version bump + license change.
        fs::write(
            root.join(".git/refs/heads/main"),
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n",
        )
        .unwrap();
        let clock_toml = root.join("clock-widget/plugin.toml");
        let text = fs::read_to_string(&clock_toml)
            .unwrap()
            .replace("1.2.0", "1.3.0");
        fs::write(&clock_toml, text).unwrap();
        let catalog2 = read_source_catalog(&source, &root).unwrap();
        let check = check_lockfile(&lockfile, &catalog2);
        assert_eq!(check.entries[0].status, "update-available");

        // A branch name is not a pin.
        let mut bad = lockfile.clone();
        bad.components[0].commit = "main".into();
        assert!(!bad.validate().is_empty());
    }

    #[test]
    fn component_install_trust_flow() {
        let tmp = TempDir::new("install");
        let root = tmp.path().join("source");
        fs::create_dir_all(&root).unwrap();
        make_fixture(&root);
        let source = local_source(&root);
        let catalog = read_source_catalog(&source, &root).unwrap();
        let library = tmp.path().join("library");

        // Sandboxed is refused for Luau code, honestly.
        let err = plan_component_install(
            &source,
            &catalog,
            "alice.clock-widget",
            &library,
            "sandboxed",
        )
        .unwrap_err();
        assert_eq!(err.code, "TRUST_SANDBOX_UNAVAILABLE");

        // Native needs the unsandboxed acknowledgement.
        let plan =
            plan_component_install(&source, &catalog, "alice.clock-widget", &library, "native")
                .unwrap();
        assert!(plan.warnings.iter().any(|w| w.contains("unsandboxed")));
        assert!(plan.warnings.iter().any(|w| w.contains("GPL-3.0-only")));
        assert!(plan.warnings.iter().any(|w| w.contains("curl")));
        assert!(!library.exists(), "planning writes nothing");
        let err = apply_component_install(&plan, false, false).unwrap_err();
        assert_eq!(err.code, "TRUST_ACKNOWLEDGEMENT_REQUIRED");
        let report = apply_component_install(&plan, false, true).unwrap();
        assert_eq!(report.state, "installed");
        assert!(Path::new(&report.install_dir).join("widget.luau").is_file());
        assert!(Path::new(&report.record_path).is_file());
        assert!(is_commit_hash(&report.lock_component.commit));

        // Try-then-promote for the data-only palette pack.
        let plan = plan_component_install(
            &source,
            &catalog,
            "bob.palette-pack",
            &library,
            "try-then-promote",
        )
        .unwrap();
        assert_eq!(plan.state, "try");
        let staged = apply_component_install(&plan, false, false).unwrap();
        assert!(staged.install_dir.contains(".try"));
        let promoted =
            promote_component(&library, "bob.palette-pack", "0.3.0", false, false).unwrap();
        assert_eq!(promoted.state, "installed");
        assert!(!Path::new(&staged.install_dir).join("colors.json").exists());
        assert!(Path::new(&promoted.install_dir)
            .join("colors.json")
            .is_file());

        // Discard removes only recorded staged files.
        let plan = plan_component_install(
            &source,
            &catalog,
            "alice.clock-widget",
            &library,
            "try-then-promote",
        )
        .unwrap();
        apply_component_install(&plan, false, false).unwrap();
        let deleted = discard_component(&library, "alice.clock-widget", "1.2.0", false).unwrap();
        assert_eq!(deleted.len(), 3);
    }

    #[test]
    fn namespace_ids() {
        assert_eq!(
            namespace_id("Alice Liddell", "Clock Widget!").as_deref(),
            Some("alice-liddell.clock-widget")
        );
        assert!(is_namespace_id("alice.clock-widget"));
        assert!(!is_namespace_id("alice"));
        assert!(!is_namespace_id("Alice.Clock"));
        assert_eq!(namespace_id("", "x"), None);
    }
}
