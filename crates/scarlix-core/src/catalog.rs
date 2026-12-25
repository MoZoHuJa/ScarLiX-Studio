//! Local catalog (Milestone I3): browse themes you already have,
//! try them live in Studio, install only on purpose.
//!
//! Data sources are strictly local: SUDP project directories and
//! `.tar.gz` packages the user points Studio at, plus the bundled
//! sample. Nothing is downloaded and no foreign theme/plugin is
//! fetched automatically; a future remote source must go through
//! the same trust model first.
//!
//! Trust model (author-facing, honest by construction):
//! - `own`: a project directory on this machine (created or
//!   captured here); still appearance data, never executed.
//! - `local-unverified`: a package file from disk. Checksums are
//!   verified on inspect; an HMAC signature (Milestone K3) proves
//!   shared-key possession, not a public identity, so the author
//!   is still whoever the manifest claims.
//! - `unknown-author`: no author/license metadata to judge by.
//!
//! Warnings name exactly what is missing instead of a trust score.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::package::{inspect_package, package_theme_tokens};
use crate::storage::open_project;
use crate::theme::ThemeTokens;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CatalogSourceKind {
    LocalProject,
    LocalPackage,
    BundledSample,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TrustLevel {
    Own,
    LocalUnverified,
    UnknownAuthor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: Option<String>,
    pub license: Option<String>,
    pub description: Option<String>,
    /// Adapter ids the theme targets (declared dependencies).
    pub dependencies: Vec<String>,
    /// Declared package permissions, when the source declares any.
    pub permissions: Vec<String>,
    /// `None` = unknown (no tokens could be read), never guessed.
    pub is_dark: Option<bool>,
    pub dominant_color: Option<String>,
    pub hue_family: Option<String>,
    /// Preview palette (token order: background, surface, primary,
    /// secondary, accent, text) for the card's large swatch strip.
    pub palette: Vec<String>,
    /// Full tokens for live try/preview, when readable.
    pub tokens: Option<ThemeTokens>,
    pub source_kind: CatalogSourceKind,
    /// Local path of the project/package (never exported).
    pub source_path: Option<String>,
    pub trust: TrustLevel,
    pub warnings: Vec<String>,
}

fn parse_hex(color: &str) -> Option<(u8, u8, u8)> {
    let hex = color.strip_prefix('#')?;
    if (hex.len() != 6 && hex.len() != 8) || !hex.is_ascii() {
        return None;
    }
    Some((
        u8::from_str_radix(&hex[0..2], 16).ok()?,
        u8::from_str_radix(&hex[2..4], 16).ok()?,
        u8::from_str_radix(&hex[4..6], 16).ok()?,
    ))
}

/// Relative luminance (sRGB, WCAG coefficients) in 0..=1.
pub fn luminance(color: &str) -> Option<f64> {
    let (r, g, b) = parse_hex(color)?;
    let f = |v: u8| {
        let v = f64::from(v) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    Some(0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b))
}

pub fn is_dark_tokens(tokens: &ThemeTokens) -> Option<bool> {
    tokens
        .colors
        .get("background")
        .and_then(|c| luminance(c))
        .map(|l| l < 0.35)
}

/// The color a card is recognized by: the theme's primary, falling
/// back to the most saturated of secondary/accent when a theme has
/// no primary. (Midnight's accent is slightly more saturated than
/// its violet primary; the card should still read violet.)
pub fn dominant_color(tokens: &ThemeTokens) -> Option<String> {
    if let Some(primary) = tokens.colors.get("primary") {
        if parse_hex(primary).is_some() {
            return Some(primary.clone());
        }
    }
    let mut best: Option<(i32, String)> = None;
    for name in ["secondary", "accent"] {
        if let Some(color) = tokens.colors.get(name) {
            if let Some((r, g, b)) = parse_hex(color) {
                let spread = i32::from(r.max(g).max(b)) - i32::from(r.min(g).min(b));
                if best.as_ref().is_none_or(|(s, _)| spread > *s) {
                    best = Some((spread, color.clone()));
                }
            }
        }
    }
    best.map(|(_, c)| c)
}

/// Coarse hue family for the color filter. Low-saturation colors
/// are `neutral` rather than a pretend hue.
pub fn hue_family(color: &str) -> Option<&'static str> {
    let (r, g, b) = parse_hex(color)?;
    let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if max - min < 24.0 {
        return Some("neutral");
    }
    let hue = if max == r {
        60.0 * (((g - b) / (max - min)) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / (max - min) + 2.0)
    } else {
        60.0 * ((r - g) / (max - min) + 4.0)
    };
    let hue = if hue < 0.0 { hue + 360.0 } else { hue };
    Some(match hue {
        h if h < 15.0 || h >= 345.0 => "red",
        h if h < 45.0 => "orange",
        h if h < 70.0 => "yellow",
        h if h < 160.0 => "green",
        h if h < 200.0 => "cyan",
        h if h < 245.0 => "blue",
        h if h < 290.0 => "violet",
        _ => "pink",
    })
}

fn preview_palette(tokens: &ThemeTokens) -> Vec<String> {
    [
        "background",
        "surface",
        "surfaceElevated",
        "primary",
        "secondary",
        "accent",
        "text",
    ]
    .iter()
    .filter_map(|name| tokens.colors.get(*name).cloned())
    .collect()
}

/// Assess trust from source + declared metadata. Signature
/// verification does not exist yet, so a package can never rise
/// above `local-unverified` here — the warning says so.
pub fn assess_trust(
    kind: CatalogSourceKind,
    author: Option<&str>,
    license: Option<&str>,
) -> (TrustLevel, Vec<String>) {
    let mut warnings = Vec::new();
    if author.is_none_or(|a| a.trim().is_empty() || a == "unknown") {
        warnings.push("No author declared; treat the origin as unknown.".into());
    }
    if license.is_none_or(|l| l.trim().is_empty()) {
        warnings.push("No license declared; do not redistribute this theme.".into());
    }
    let trust = match kind {
        CatalogSourceKind::LocalProject | CatalogSourceKind::BundledSample => TrustLevel::Own,
        CatalogSourceKind::LocalPackage => {
            warnings.push(
                "Package checksums are verified on inspect; HMAC signatures prove shared-key possession, not publisher identity (see Package Library)."
                    .into(),
            );
            if author.is_none_or(|a| a.trim().is_empty() || a == "unknown") {
                TrustLevel::UnknownAuthor
            } else {
                TrustLevel::LocalUnverified
            }
        }
    };
    (trust, warnings)
}

fn entry_from_tokens(mut entry: CatalogEntry, tokens: Option<ThemeTokens>) -> CatalogEntry {
    if let Some(tokens) = &tokens {
        entry.is_dark = is_dark_tokens(tokens);
        entry.dominant_color = dominant_color(tokens);
        entry.hue_family = entry
            .dominant_color
            .as_deref()
            .and_then(hue_family)
            .map(str::to_string);
        entry.palette = preview_palette(tokens);
    }
    entry.tokens = tokens;
    entry
}

/// Catalog card for a local SUDP project directory.
pub fn catalog_entry_from_project(dir: &Path) -> Result<CatalogEntry, crate::ProjectError> {
    let data = open_project(dir)?;
    let meta = &data.manifest.project;
    let author = meta.authors.first().map(|a| a.name.clone());
    let (trust, warnings) = assess_trust(
        CatalogSourceKind::LocalProject,
        author.as_deref(),
        meta.license.as_deref(),
    );
    let entry = CatalogEntry {
        id: meta.id.clone(),
        name: meta.name.clone(),
        version: meta.version.clone(),
        author,
        license: meta.license.clone(),
        description: meta.description.clone(),
        dependencies: data
            .manifest
            .targets
            .iter()
            .map(|t| t.adapter_id.clone())
            .collect(),
        permissions: Vec::new(),
        is_dark: None,
        dominant_color: None,
        hue_family: None,
        palette: Vec::new(),
        tokens: None,
        source_kind: CatalogSourceKind::LocalProject,
        source_path: Some(dir.display().to_string()),
        trust,
        warnings,
    };
    Ok(entry_from_tokens(entry, data.tokens))
}

/// Catalog card for a local package file. Inspect verifies
/// checksums without extracting; tokens are read for preview only.
pub fn catalog_entry_from_package(path: &Path) -> Result<CatalogEntry, crate::ProjectError> {
    let inspect = inspect_package(path)?;
    let manifest = &inspect.manifest;
    let (trust, mut warnings) = assess_trust(
        CatalogSourceKind::LocalPackage,
        Some(&manifest.author),
        Some(&manifest.license),
    );
    warnings.extend(inspect.warnings.iter().cloned());
    let tokens = package_theme_tokens(path).ok().flatten();
    if tokens.is_none() {
        warnings.push("No readable theme tokens in this package; preview unavailable.".into());
    }
    let entry = CatalogEntry {
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        author: Some(manifest.author.clone()),
        license: Some(manifest.license.clone()),
        description: manifest.description.clone(),
        dependencies: manifest
            .targets
            .iter()
            .map(|t| t.adapter_id.clone())
            .collect(),
        permissions: manifest.permissions.clone(),
        is_dark: None,
        dominant_color: None,
        hue_family: None,
        palette: Vec::new(),
        tokens: None,
        source_kind: CatalogSourceKind::LocalPackage,
        source_path: Some(path.display().to_string()),
        trust,
        warnings,
    };
    Ok(entry_from_tokens(entry, tokens))
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogFilter {
    #[serde(default)]
    pub query: String,
    /// Hue family name (`violet`, `cyan`, …) or `None` for all.
    #[serde(default)]
    pub hue_family: Option<String>,
    /// `Some(true)` dark only, `Some(false)` light only.
    #[serde(default)]
    pub dark_only: Option<bool>,
}

pub fn filter_catalog<'a>(
    entries: &'a [CatalogEntry],
    filter: &CatalogFilter,
) -> Vec<&'a CatalogEntry> {
    let query = filter.query.trim().to_ascii_lowercase();
    entries
        .iter()
        .filter(|entry| {
            if !query.is_empty() {
                let haystack = format!(
                    "{} {} {} {}",
                    entry.name,
                    entry.id,
                    entry.author.as_deref().unwrap_or_default(),
                    entry.description.as_deref().unwrap_or_default()
                )
                .to_ascii_lowercase();
                if !haystack.contains(&query) {
                    return false;
                }
            }
            if let Some(hue) = &filter.hue_family {
                if entry.hue_family.as_deref() != Some(hue.as_str()) {
                    return false;
                }
            }
            if let Some(dark) = filter.dark_only {
                if entry.is_dark != Some(dark) {
                    return false;
                }
            }
            true
        })
        .collect()
}

/// Scan user-chosen local sources: each path may be a project
/// directory, a directory containing project directories / package
/// files (one level), or a package file. Unreadable candidates are
/// reported as warnings, never silently swallowed or executed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogScan {
    pub entries: Vec<CatalogEntry>,
    pub warnings: Vec<String>,
}

pub fn scan_catalog(sources: &[PathBuf]) -> CatalogScan {
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    let consider = |path: &Path, entries: &mut Vec<CatalogEntry>, warnings: &mut Vec<String>| {
        if path.is_dir() && path.join(crate::storage::MANIFEST_FILE).is_file() {
            match catalog_entry_from_project(path) {
                Ok(entry) => entries.push(entry),
                Err(e) => warnings.push(format!("{}: {e}", path.display())),
            }
        } else if path.is_file()
            && path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with(".tar.gz"))
        {
            match catalog_entry_from_package(path) {
                Ok(entry) => entries.push(entry),
                Err(e) => warnings.push(format!("{}: {e}", path.display())),
            }
        }
    };
    for source in sources {
        if source.is_dir() && !source.join(crate::storage::MANIFEST_FILE).is_file() {
            // A library directory: one level of projects/packages.
            match std::fs::read_dir(source) {
                Ok(read) => {
                    let mut children: Vec<PathBuf> =
                        read.filter_map(|e| e.ok().map(|e| e.path())).collect();
                    children.sort();
                    for child in children {
                        consider(&child, &mut entries, &mut warnings);
                    }
                }
                Err(e) => warnings.push(format!("{}: {e}", source.display())),
            }
        } else {
            consider(source, &mut entries, &mut warnings);
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    CatalogScan { entries, warnings }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> ThemeTokens {
        ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap()
    }

    #[test]
    fn midnight_is_dark_violet_dominant() {
        let tokens = tokens();
        assert_eq!(is_dark_tokens(&tokens), Some(true));
        let dominant = dominant_color(&tokens).unwrap();
        assert_eq!(hue_family(&dominant), Some("violet"), "{dominant}");
        assert_eq!(hue_family("#808080"), Some("neutral"));
        assert_eq!(hue_family("#00FF00"), Some("green"));
        assert_eq!(hue_family("not-a-color"), None);
    }

    #[test]
    fn trust_model_never_overclaims() {
        let (trust, warnings) =
            assess_trust(CatalogSourceKind::LocalPackage, Some("Anna"), Some("MIT"));
        assert_eq!(trust, TrustLevel::LocalUnverified);
        assert!(warnings
            .iter()
            .any(|w| w.contains("not publisher identity")));
        let (trust, warnings) = assess_trust(CatalogSourceKind::LocalPackage, None, None);
        assert_eq!(trust, TrustLevel::UnknownAuthor);
        assert_eq!(warnings.len(), 3);
        let (trust, _) = assess_trust(CatalogSourceKind::LocalProject, Some("Me"), None);
        assert_eq!(trust, TrustLevel::Own);
    }

    #[test]
    fn filter_by_query_hue_and_darkness() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/themes/midnight");
        let entry = catalog_entry_from_project(&dir).unwrap();
        assert_eq!(entry.name, "Midnight");
        assert_eq!(entry.is_dark, Some(true));
        assert_eq!(entry.author.as_deref(), Some("Example Author"));
        assert!(entry.dependencies.contains(&"scarlix.noctalia".to_string()));
        assert!(!entry.palette.is_empty());
        let entries = vec![entry];
        let by_hue = CatalogFilter {
            hue_family: Some("violet".into()),
            ..Default::default()
        };
        assert_eq!(filter_catalog(&entries, &by_hue).len(), 1);
        let light_only = CatalogFilter {
            dark_only: Some(false),
            ..Default::default()
        };
        assert_eq!(filter_catalog(&entries, &light_only).len(), 0);
        let by_query = CatalogFilter {
            query: "mid".into(),
            ..Default::default()
        };
        assert_eq!(filter_catalog(&entries, &by_query).len(), 1);
    }

    #[test]
    fn scan_library_directory_one_level() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/themes");
        let scan = scan_catalog(&[dir]);
        assert_eq!(scan.entries.len(), 1);
        assert_eq!(scan.entries[0].source_kind, CatalogSourceKind::LocalProject);
    }
}
