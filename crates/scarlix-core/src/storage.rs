//! Project filesystem layer (guide sections 6, 18): create, open and
//! save SUDP projects on disk.
//!
//! Safety rules enforced here, not trusted to callers:
//! - create refuses a non-empty directory and never overwrites;
//! - open fully validates manifest and theme tokens, preserves unknown
//!   fields, and rejects foreign format majors with a stable code;
//! - save validates before writing anything, writes atomically
//!   (temp file in the same directory + rename), and only ever writes
//!   project-relative paths that resolve inside the project directory
//!   (traversal and symlink escapes are refused).

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;

use crate::migration::{MigrationRegistry, CURRENT_FORMAT_VERSION};
use crate::project::{Content, ProjectManifest, ProjectMeta};
use crate::theme::ThemeTokens;
use crate::validate::{is_safe_relative_path, ValidationError};

pub const MANIFEST_FILE: &str = "project.sudp.json";
pub const DEFAULT_THEME_PATH: &str = "theme/tokens.json";

/// Structured project error with a stable machine-readable code.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectError {
    pub code: &'static str,
    pub message: String,
    pub issues: Vec<ValidationError>,
}

impl ProjectError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            issues: Vec::new(),
        }
    }

    pub fn invalid(issues: Vec<ValidationError>) -> Self {
        Self {
            code: "PROJECT_INVALID",
            message: format!("project failed validation ({} issue(s))", issues.len()),
            issues,
        }
    }

    fn io(context: &str, e: &std::io::Error) -> Self {
        Self::new("IO_ERROR", format!("{context}: {e}"))
    }
}

impl std::fmt::Display for ProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for ProjectError {}

/// A fully loaded, validated project.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectData {
    pub manifest: ProjectManifest,
    pub tokens: Option<ThemeTokens>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub path: String,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(rename = "type")]
    pub project_type: String,
    pub format_version: String,
    pub targets: Vec<String>,
    pub has_theme: bool,
    pub color_count: usize,
}

pub(crate) fn atomic_write(path: &Path, contents: &str) -> Result<(), ProjectError> {
    atomic_write_bytes(path, contents.as_bytes())
}

pub(crate) fn atomic_write_bytes(path: &Path, contents: &[u8]) -> Result<(), ProjectError> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .ok_or_else(|| ProjectError::new("PATH_INVALID", "destination has no parent directory"))?;
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let tmp = parent.join(format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let write_tmp = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(contents)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_tmp {
        let _ = fs::remove_file(&tmp);
        return Err(ProjectError::io(&format!("writing {}", path.display()), &e));
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(ProjectError::io(
            &format!("replacing {}", path.display()),
            &e,
        ));
    }
    // fsync the parent directory so the rename itself is durable
    // (audit N3). Best-effort: some filesystems reject dir fsync.
    if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

/// Read at most `max_bytes` from a regular file, refusing symlinks.
/// Used for manifests/records so a planted huge or symlinked file
/// cannot exhaust memory or escape the project (audit S2).
pub(crate) fn read_bounded(path: &Path, max_bytes: u64) -> Result<Vec<u8>, ProjectError> {
    use std::io::Read as _;
    let meta = fs::symlink_metadata(path)
        .map_err(|e| ProjectError::io(&format!("reading {}", path.display()), &e))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(ProjectError::new(
            "PATH_INVALID",
            format!("{} is not a regular file", path.display()),
        ));
    }
    if meta.len() > max_bytes {
        return Err(ProjectError::new(
            "FILE_TOO_LARGE",
            format!(
                "{} is {} bytes, over the {max_bytes} byte limit",
                path.display(),
                meta.len()
            ),
        ));
    }
    let mut buf = Vec::new();
    fs::File::open(path)
        .map_err(|e| ProjectError::io(&format!("reading {}", path.display()), &e))?
        .take(max_bytes + 1)
        .read_to_end(&mut buf)
        .map_err(|e| ProjectError::io(&format!("reading {}", path.display()), &e))?;
    if buf.len() as u64 > max_bytes {
        return Err(ProjectError::new(
            "FILE_TOO_LARGE",
            format!("{} exceeds the {max_bytes} byte limit", path.display()),
        ));
    }
    Ok(buf)
}

pub(crate) fn read_string_bounded(path: &Path, max_bytes: u64) -> Result<String, ProjectError> {
    let bytes = read_bounded(path, max_bytes)?;
    String::from_utf8(bytes).map_err(|_| {
        ProjectError::new(
            "FILE_INVALID",
            format!("{} is not valid UTF-8", path.display()),
        )
    })
}

/// Resolve `relative` inside `dir`, refusing traversal and symlink
/// escapes. `relative` must already be a safe relative path; the
/// canonical check additionally catches symlinked components.
pub(crate) fn resolve_inside(dir: &Path, relative: &str) -> Result<PathBuf, ProjectError> {
    if !is_safe_relative_path(relative) {
        return Err(ProjectError::new(
            "PATH_TRAVERSAL",
            format!("path must be project-relative without traversal, got {relative:?}"),
        ));
    }
    let mut joined = dir.to_path_buf();
    for component in Path::new(relative).components() {
        match component {
            Component::Normal(part) => joined.push(part),
            _ => {
                return Err(ProjectError::new(
                    "PATH_TRAVERSAL",
                    format!("path must be project-relative without traversal, got {relative:?}"),
                ))
            }
        }
    }
    // If the destination (or its nearest existing ancestor) resolves
    // outside the project via a symlink, refuse.
    let canonical_dir = dir
        .canonicalize()
        .map_err(|e| ProjectError::io(&format!("resolving {}", dir.display()), &e))?;
    let mut ancestor = joined.as_path();
    loop {
        if let Ok(canonical) = ancestor.canonicalize() {
            if !canonical.starts_with(&canonical_dir) {
                return Err(ProjectError::new(
                    "PATH_TRAVERSAL",
                    format!("path {relative:?} resolves outside the project directory"),
                ));
            }
            break;
        }
        match ancestor.parent() {
            Some(parent) => ancestor = parent,
            None => break,
        }
    }
    Ok(joined)
}

fn validate_all(
    manifest: &ProjectManifest,
    tokens: Option<&ThemeTokens>,
) -> Result<(), ProjectError> {
    let mut issues = manifest.validate();
    if let Some(tokens) = tokens {
        issues.extend(tokens.validate());
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(ProjectError::invalid(issues))
    }
}

/// Create a new theme project in `dir` from `meta` and starting
/// `tokens`. Refuses a non-empty directory; never overwrites.
pub fn create_project(
    dir: &Path,
    meta: ProjectMeta,
    tokens: ThemeTokens,
) -> Result<ProjectData, ProjectError> {
    let manifest = ProjectManifest {
        schema: None,
        format: "SUDP".into(),
        format_version: CURRENT_FORMAT_VERSION.into(),
        project: meta,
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
    };
    validate_all(&manifest, Some(&tokens))?;

    if dir.exists() {
        if !dir.is_dir() {
            return Err(ProjectError::new(
                "PROJECT_DIR_NOT_EMPTY",
                format!("{} exists and is not a directory", dir.display()),
            ));
        }
        let mut entries = fs::read_dir(dir)
            .map_err(|e| ProjectError::io(&format!("reading {}", dir.display()), &e))?;
        if entries.next().is_some() {
            return Err(ProjectError::new(
                "PROJECT_DIR_NOT_EMPTY",
                format!(
                    "{} is not empty; refusing to create a project over existing files",
                    dir.display()
                ),
            ));
        }
    } else {
        fs::create_dir_all(dir)
            .map_err(|e| ProjectError::io(&format!("creating {}", dir.display()), &e))?;
    }

    let theme_path = resolve_inside(dir, DEFAULT_THEME_PATH)?;
    if let Some(parent) = theme_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| ProjectError::io(&format!("creating {}", parent.display()), &e))?;
    }
    // Tokens first, manifest last: a manifest on disk means a complete
    // project, so a failure midway never leaves a half-openable one.
    atomic_write(
        &theme_path,
        &crate::theme_engine::canonical_tokens_json(&tokens),
    )?;
    atomic_write(
        &dir.join(MANIFEST_FILE),
        &serde_json::to_string_pretty(&manifest).expect("manifest serializes"),
    )?;
    Ok(ProjectData {
        manifest,
        tokens: Some(tokens),
    })
}

/// Open and fully validate the project in `dir`. Unknown fields from
/// compatible minor versions are preserved; opening never rewrites
/// anything on disk and never executes project content.
pub fn open_project(dir: &Path) -> Result<ProjectData, ProjectError> {
    let manifest_path = dir.join(MANIFEST_FILE);
    if !manifest_path.is_file() {
        return Err(ProjectError::new(
            "MANIFEST_NOT_FOUND",
            format!("no {MANIFEST_FILE} in {}", dir.display()),
        ));
    }
    // Bounded, symlink-refusing read (audit S2): a planted huge or
    // symlinked manifest must not exhaust memory or escape the project.
    let text = read_string_bounded(&manifest_path, 4 * 1024 * 1024)?;
    let raw: serde_json::Value = serde_json::from_str(&text).map_err(|e| {
        ProjectError::new(
            "MANIFEST_INVALID_JSON",
            format!("{MANIFEST_FILE} is not valid JSON ({e})"),
        )
    })?;
    let raw = MigrationRegistry::builtin().migrate_to_current(raw)?;
    let manifest: ProjectManifest = serde_json::from_value(raw).map_err(|e| {
        ProjectError::new(
            "MANIFEST_INVALID_JSON",
            format!("{MANIFEST_FILE} does not match the SUDP manifest shape ({e})"),
        )
    })?;

    let tokens = match &manifest.content.theme {
        Some(theme_rel) => {
            let theme_path = resolve_inside(dir, theme_rel)?;
            if !theme_path.is_file() {
                return Err(ProjectError::new(
                    "THEME_NOT_FOUND",
                    format!("theme file {theme_rel:?} referenced by the manifest is missing"),
                ));
            }
            let text = read_string_bounded(&theme_path, 1024 * 1024)?;
            Some(
                ThemeTokens::from_json(&text)
                    .map_err(|e| ProjectError::new("TOKENS_INVALID_JSON", e.to_string()))?,
            )
        }
        None => None,
    };
    validate_all(&manifest, tokens.as_ref())?;
    Ok(ProjectData { manifest, tokens })
}

/// Validate the project in `dir` without returning its data. The
/// returned issues are empty for a valid project; structural problems
/// (missing manifest, foreign major) are errors with stable codes.
pub fn validate_project(dir: &Path) -> Result<Vec<ValidationError>, ProjectError> {
    match open_project(dir) {
        Ok(_) => Ok(Vec::new()),
        Err(e) if e.code == "PROJECT_INVALID" => Ok(e.issues),
        Err(e) => Err(e),
    }
}

/// Save `manifest` (and `tokens`, when the manifest references a
/// theme) into the existing project in `dir`. Validates everything
/// before writing; each file is replaced atomically, so invalid data
/// or a crash mid-save never destroys the previous project.
pub fn save_project(
    dir: &Path,
    manifest: &ProjectManifest,
    tokens: Option<&ThemeTokens>,
) -> Result<ProjectData, ProjectError> {
    if !dir.join(MANIFEST_FILE).is_file() {
        return Err(ProjectError::new(
            "PROJECT_NOT_FOUND",
            format!(
                "no {MANIFEST_FILE} in {}; create the project first",
                dir.display()
            ),
        ));
    }
    validate_all(manifest, tokens)?;
    if manifest.content.theme.is_some() && tokens.is_none() {
        return Err(ProjectError::new(
            "TOKENS_MISSING",
            "manifest references a theme but no tokens were provided to save",
        ));
    }
    if let (Some(theme_rel), Some(tokens)) = (&manifest.content.theme, tokens) {
        let theme_path = resolve_inside(dir, theme_rel)?;
        if let Some(parent) = theme_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| ProjectError::io(&format!("creating {}", parent.display()), &e))?;
            // Re-resolve after creating parents so a symlinked parent
            // created in between cannot redirect the write outside.
            let theme_path = resolve_inside(dir, theme_rel)?;
            atomic_write(
                &theme_path,
                &crate::theme_engine::canonical_tokens_json(tokens),
            )?;
        }
    }
    atomic_write(
        &dir.join(MANIFEST_FILE),
        &serde_json::to_string_pretty(manifest).expect("manifest serializes"),
    )?;
    Ok(ProjectData {
        manifest: manifest.clone(),
        tokens: tokens.cloned(),
    })
}

pub fn project_summary(dir: &Path) -> Result<ProjectSummary, ProjectError> {
    let data = open_project(dir)?;
    let meta = &data.manifest.project;
    Ok(ProjectSummary {
        path: dir.display().to_string(),
        id: meta.id.clone(),
        name: meta.name.clone(),
        version: meta.version.clone(),
        project_type: serde_json::to_value(meta.project_type)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default(),
        format_version: data.manifest.format_version.clone(),
        targets: data
            .manifest
            .targets
            .iter()
            .map(|t| t.adapter_id.clone())
            .collect(),
        has_theme: data.tokens.is_some(),
        color_count: data.tokens.as_ref().map_or(0, |t| t.colors.len()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::ProjectType;
    use std::sync::atomic::AtomicU64;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "scarlix-core-test-{label}-{}-{}",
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

    fn meta() -> ProjectMeta {
        ProjectMeta {
            id: "org.example.test-theme".into(),
            name: "Test".into(),
            description: None,
            version: "0.1.0".into(),
            project_type: ProjectType::Theme,
            license: None,
            authors: Vec::new(),
        }
    }

    fn tokens() -> ThemeTokens {
        ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap()
    }

    fn temp_files(dir: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(current) = stack.pop() {
            for entry in fs::read_dir(&current).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .contains(".tmp-")
                {
                    found.push(path);
                }
            }
        }
        found
    }

    #[test]
    fn create_open_save_open_round_trip() {
        let tmp = TempDir::new("roundtrip");
        let dir = tmp.path().join("proj");
        let created = create_project(&dir, meta(), tokens()).unwrap();
        let opened = open_project(&dir).unwrap();
        assert_eq!(created, opened);

        let mut manifest = opened.manifest.clone();
        manifest.project.name = "Renamed".into();
        manifest.project.version = "0.2.0".into();
        save_project(&dir, &manifest, opened.tokens.as_ref()).unwrap();
        let reopened = open_project(&dir).unwrap();
        assert_eq!(reopened.manifest.project.name, "Renamed");
        assert_eq!(reopened.tokens, opened.tokens);
        assert!(temp_files(&dir).is_empty());
        assert_eq!(validate_project(&dir).unwrap(), vec![]);
        let summary = project_summary(&dir).unwrap();
        assert_eq!(summary.id, "org.example.test-theme");
        assert_eq!(summary.color_count, 12);
    }

    #[test]
    fn create_refuses_non_empty_dir() {
        let tmp = TempDir::new("nonempty");
        fs::write(tmp.path().join("keep.txt"), "keep").unwrap();
        let err = create_project(tmp.path(), meta(), tokens()).unwrap_err();
        assert_eq!(err.code, "PROJECT_DIR_NOT_EMPTY");
        assert_eq!(
            fs::read_to_string(tmp.path().join("keep.txt")).unwrap(),
            "keep"
        );
    }

    #[test]
    fn open_rejects_foreign_major_and_bad_json() {
        let tmp = TempDir::new("major");
        let dir = tmp.path().join("proj");
        create_project(&dir, meta(), tokens()).unwrap();
        let manifest_path = dir.join(MANIFEST_FILE);
        let text = fs::read_to_string(&manifest_path).unwrap();
        fs::write(&manifest_path, text.replace("\"1.0.0\"", "\"2.0.0\"")).unwrap();
        assert_eq!(
            open_project(&dir).unwrap_err().code,
            "UNSUPPORTED_FORMAT_VERSION"
        );
        fs::write(&manifest_path, "{not json").unwrap();
        assert_eq!(
            open_project(&dir).unwrap_err().code,
            "MANIFEST_INVALID_JSON"
        );
    }

    #[test]
    fn unknown_fields_survive_round_trip() {
        let tmp = TempDir::new("unknown");
        let dir = tmp.path().join("proj");
        create_project(&dir, meta(), tokens()).unwrap();
        let manifest_path = dir.join(MANIFEST_FILE);
        let mut value: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
        value["formatVersion"] = "1.1.0".into();
        value["futureField"] = serde_json::json!({"a": 1});
        fs::write(&manifest_path, value.to_string()).unwrap();

        let opened = open_project(&dir).unwrap();
        assert!(opened.manifest.extra.contains_key("futureField"));
        save_project(&dir, &opened.manifest, opened.tokens.as_ref()).unwrap();
        let reopened = open_project(&dir).unwrap();
        assert!(reopened.manifest.extra.contains_key("futureField"));
    }

    #[test]
    fn save_with_invalid_data_changes_nothing() {
        let tmp = TempDir::new("atomic");
        let dir = tmp.path().join("proj");
        let created = create_project(&dir, meta(), tokens()).unwrap();
        let manifest_before = fs::read_to_string(dir.join(MANIFEST_FILE)).unwrap();
        let tokens_before = fs::read_to_string(dir.join(DEFAULT_THEME_PATH)).unwrap();

        let mut bad_tokens = created.tokens.clone().unwrap();
        bad_tokens.colors.insert("primary".into(), "purple".into());
        let err = save_project(&dir, &created.manifest, Some(&bad_tokens)).unwrap_err();
        assert_eq!(err.code, "PROJECT_INVALID");
        assert_eq!(
            fs::read_to_string(dir.join(MANIFEST_FILE)).unwrap(),
            manifest_before
        );
        assert_eq!(
            fs::read_to_string(dir.join(DEFAULT_THEME_PATH)).unwrap(),
            tokens_before
        );
        assert!(temp_files(&dir).is_empty());
    }

    #[test]
    fn traversal_theme_path_refused() {
        let tmp = TempDir::new("traversal");
        let dir = tmp.path().join("proj");
        let created = create_project(&dir, meta(), tokens()).unwrap();
        let mut manifest = created.manifest.clone();
        manifest.content.theme = Some("../escape.json".into());
        let err = save_project(&dir, &manifest, created.tokens.as_ref()).unwrap_err();
        // Rejected by validation and/or path resolution; never written.
        assert!(matches!(err.code, "PROJECT_INVALID" | "PATH_TRAVERSAL"));
        assert!(!tmp.path().join("escape.json").exists());

        // Same refusal on open when the manifest on disk points outside.
        let manifest_path = dir.join(MANIFEST_FILE);
        let mut value: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
        value["content"]["theme"] = "../escape.json".into();
        fs::write(&manifest_path, value.to_string()).unwrap();
        assert!(open_project(&dir).is_err());
    }

    #[test]
    fn open_missing_project_and_save_without_create() {
        let tmp = TempDir::new("missing");
        assert_eq!(
            open_project(tmp.path()).unwrap_err().code,
            "MANIFEST_NOT_FOUND"
        );
        let dir = tmp.path().join("proj");
        let created = create_project(&dir, meta(), tokens()).unwrap();
        let other = tmp.path().join("other");
        fs::create_dir_all(&other).unwrap();
        assert_eq!(
            save_project(&other, &created.manifest, created.tokens.as_ref())
                .unwrap_err()
                .code,
            "PROJECT_NOT_FOUND"
        );
    }
}
