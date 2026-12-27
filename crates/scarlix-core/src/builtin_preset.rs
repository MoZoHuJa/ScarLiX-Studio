//! Built-in presets, one command (Starship-inspired, own code).
//!
//! `scarlix-studio preset <id> -o <dir>` materialises a built-in
//! preset as a rice project directory (`project.sudp.json`,
//! `rice/rice.json`, `theme/tokens.json`, `README.md`). Like
//! Starship, it refuses to overwrite existing files unless the
//! caller explicitly approves (`--force` / GUI confirmation), and
//! the write goes through the transactional apply with backup and
//! undo. A preset is data only; nothing is executed and live
//! desktop configuration is never touched.

use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::palette::{generate_from_offline, offline_palettes, PaletteMode};
use crate::project::{Author, Content, ProjectManifest, ProjectMeta, ProjectType, TargetRef};
use crate::rice::{
    canonical_rice_json, is_featured_template, rice_from_template, rice_templates, BarForm,
    BarPosition,
};
use crate::storage::{atomic_write_bytes, resolve_inside, ProjectError, MANIFEST_FILE};
use crate::theme::ThemeTokens;
use crate::transaction::{sha256_hex, Transaction, TransactionEntry};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinPreset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub template_id: String,
    pub palette_id: String,
    pub seed_colors: Vec<String>,
    pub featured: bool,
    pub shell: String,
    pub compositor: String,
    pub bar_position: String,
    pub bar_form: String,
    pub highlights: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinPresetReport {
    pub preset_id: String,
    pub dest_dir: String,
    pub files: Vec<String>,
    pub transaction_id: String,
    pub overwritten: Vec<String>,
}

fn base_tokens() -> ThemeTokens {
    ThemeTokens::from_json(include_str!(
        "../../../examples/themes/midnight/theme/tokens.json"
    ))
    .expect("embedded midnight tokens are valid")
}

/// Built-in presets: every rice template with the default palette,
/// plus every offline palette on the cozy-top template.
pub fn builtin_presets() -> Vec<BuiltinPreset> {
    let palettes = offline_palettes();
    let default_palette = palettes
        .iter()
        .find(|p| p.id == "violet-night")
        .or_else(|| palettes.first());
    let mut presets = Vec::new();
    if let Some(palette) = default_palette {
        for (template_id, name, description) in rice_templates() {
            let palette = match template_id {
                "scarlix-gaming" => palettes
                    .iter()
                    .find(|p| p.id == "ember-dusk")
                    .unwrap_or(palette),
                "scarlix-family-focus" => palettes
                    .iter()
                    .find(|p| p.id == "forest-mist")
                    .unwrap_or(palette),
                _ => palette,
            };
            let rice = rice_from_template(template_id, name, base_tokens())
                .expect("built-in rice templates are valid");
            let highlights = match template_id {
                "scarlix-dev" => vec![
                    "niri + Noctalia".into(),
                    "CPU/RAM live chips".into(),
                    "Mod+E editor · Mod+B browser".into(),
                ],
                "scarlix-gaming" => vec![
                    "Hyprland + Noctalia".into(),
                    "No blur, no animations".into(),
                    "Mod+G Steam · gaming intent".into(),
                ],
                "scarlix-family-focus" => vec![
                    "niri + Noctalia".into(),
                    "Large readable bar".into(),
                    "Calendar + welcome card".into(),
                ],
                _ => vec![format!(
                    "{} + {}",
                    rice.compositor.target, rice.shell.target
                )],
            };
            presets.push(BuiltinPreset {
                id: template_id.to_string(),
                name: name.to_string(),
                description: description.to_string(),
                template_id: template_id.to_string(),
                palette_id: palette.id.clone(),
                seed_colors: palette.seed_colors.clone(),
                featured: is_featured_template(template_id),
                shell: rice.shell.target.clone(),
                compositor: rice.compositor.target.clone(),
                bar_position: match rice.shell.bar.position {
                    BarPosition::Top => "top",
                    BarPosition::Bottom => "bottom",
                    BarPosition::Left => "left",
                    BarPosition::Right => "right",
                }
                .into(),
                bar_form: match rice.shell.bar.form {
                    BarForm::Strip => "strip",
                    BarForm::Floating => "floating",
                    BarForm::Pills => "pills",
                    BarForm::Framed => "framed",
                }
                .into(),
                highlights,
            });
        }
    }
    for palette in &palettes {
        if presets.iter().any(|p: &BuiltinPreset| p.id == palette.id) {
            continue;
        }
        presets.push(BuiltinPreset {
            id: palette.id.clone(),
            name: palette.name.clone(),
            description: palette.description.clone(),
            template_id: "cozy-top".into(),
            palette_id: palette.id.clone(),
            seed_colors: palette.seed_colors.clone(),
            featured: false,
            shell: "noctalia".into(),
            compositor: "niri".into(),
            bar_position: "top".into(),
            bar_form: "floating".into(),
            highlights: vec!["niri + Noctalia".into()],
        });
    }
    presets
}

pub fn builtin_preset(id: &str) -> Option<BuiltinPreset> {
    builtin_presets().into_iter().find(|p| p.id == id)
}

/// Files a built-in preset writes, relative to the destination.
pub const BUILTIN_PRESET_FILES: &[&str] = &[
    MANIFEST_FILE,
    "rice/rice.json",
    "theme/tokens.json",
    "README.md",
];

/// Apply a built-in preset into `dest_dir`. Refuses to overwrite
/// any existing preset file unless `approve_overwrite` is true.
/// The write is transactional: backup, atomic writes, rollback on
/// failure, undo via the existing transaction machinery.
pub fn apply_builtin_preset(
    preset_id: &str,
    dest_dir: &Path,
    approve_overwrite: bool,
) -> Result<BuiltinPresetReport, ProjectError> {
    let preset = builtin_preset(preset_id).ok_or_else(|| {
        ProjectError::new(
            "PRESET_UNKNOWN",
            format!(
                "unknown built-in preset {preset_id:?}; known: {}",
                builtin_presets()
                    .iter()
                    .map(|p| p.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )
    })?;
    let generated =
        generate_from_offline(&base_tokens(), &preset.palette_id, PaletteMode::Midnight)?;
    let tokens = generated.tokens;
    let rice = rice_from_template(&preset.template_id, &preset.name, tokens.clone())?;
    let manifest = ProjectManifest {
        schema: None,
        format: "SUDP".into(),
        format_version: "1.0.0".into(),
        project: ProjectMeta {
            id: format!("org.scarlix.preset.{}", preset.id.replace('-', ".")),
            name: preset.name.clone(),
            version: "1.0.0".into(),
            description: Some(preset.description.clone()),
            authors: vec![Author {
                name: "ScarLiX Studio".into(),
                url: None,
            }],
            license: Some("MIT".into()),
            project_type: ProjectType::Rice,
        },
        targets: vec![
            TargetRef {
                adapter_id: format!("scarlix.{}", rice.shell.target),
                version_constraint: None,
                required: false,
            },
            TargetRef {
                adapter_id: format!("scarlix.{}", rice.compositor.target),
                version_constraint: None,
                required: false,
            },
        ],
        content: Content {
            theme: Some("theme/tokens.json".into()),
            rice: Some("rice/rice.json".into()),
            widgets: Vec::new(),
            plugins: Vec::new(),
        },
        assets: Vec::new(),
        extensions: Default::default(),
        extra: Default::default(),
    };
    let manifest_errors = manifest.validate();
    if !manifest_errors.is_empty() {
        return Err(ProjectError::invalid(manifest_errors));
    }
    let readme = format!(
        "# {} (built-in preset)\n\n{}\n\nGenerated by ScarLiX Studio from template `{}` and palette `{}`.\n\
         This is data only: open it in Studio, review the diff, and apply through\n\
         the transactional export. Undo the preset write with the apply undo.\n",
        preset.name, preset.description, preset.template_id, preset.palette_id
    );
    let contents: Vec<(&str, String)> = vec![
        (
            MANIFEST_FILE,
            format!(
                "{}\n",
                serde_json::to_string_pretty(&manifest).map_err(|e| {
                    ProjectError::new("PRESET_INVALID", format!("manifest: {e}"))
                })?
            ),
        ),
        (
            "rice/rice.json",
            format!("{}\n", canonical_rice_json(&rice)),
        ),
        (
            "theme/tokens.json",
            format!(
                "{}\n",
                serde_json::to_string_pretty(&tokens)
                    .map_err(|e| { ProjectError::new("PRESET_INVALID", format!("tokens: {e}")) })?
            ),
        ),
        ("README.md", readme),
    ];
    // Overwrite refusal comes before any write (Starship rule).
    let mut overwritten = Vec::new();
    for (relative, _) in &contents {
        if dest_dir.join(relative).exists() {
            overwritten.push(relative.to_string());
        }
    }
    if !overwritten.is_empty() && !approve_overwrite {
        return Err(ProjectError::new(
            "PRESET_OVERWRITE_REFUSED",
            format!(
                "refusing to overwrite existing file(s) in {}: {}; \
                 approve the overwrite explicitly to continue",
                dest_dir.display(),
                overwritten.join(", ")
            ),
        ));
    }
    fs::create_dir_all(dest_dir).map_err(|e| {
        ProjectError::new("IO_ERROR", format!("creating {}: {e}", dest_dir.display()))
    })?;
    let entries: Vec<TransactionEntry> = contents
        .iter()
        .map(|(relative, text)| {
            let path = dest_dir.join(relative);
            let before = if path.is_file() {
                fs::read(&path).ok().map(|bytes| sha256_hex(&bytes))
            } else {
                None
            };
            TransactionEntry {
                path: relative.to_string(),
                existed_before: before.is_some(),
                before_hash: before,
                after_hash: Some(sha256_hex(text.as_bytes())),
            }
        })
        .collect();
    let transaction = Transaction::begin(dest_dir, "builtin-preset", entries)?;
    let write_result = (|| -> Result<(), ProjectError> {
        for (relative, text) in &contents {
            let path = resolve_inside(dest_dir, relative)?;
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| {
                    ProjectError::new("IO_ERROR", format!("creating {}: {e}", parent.display()))
                })?;
            }
            let path = resolve_inside(dest_dir, relative)?;
            atomic_write_bytes(&path, text.as_bytes())?;
        }
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = transaction.rollback();
        return Err(error);
    }
    transaction.commit()?;
    Ok(BuiltinPresetReport {
        preset_id: preset.id,
        dest_dir: dest_dir.display().to_string(),
        files: contents.iter().map(|(path, _)| path.to_string()).collect(),
        transaction_id: transaction.id.clone(),
        overwritten,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transaction::undo_last_transaction;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "scarlix-builtin-preset-{tag}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn presets_cover_templates_and_palettes() {
        let presets = builtin_presets();
        assert!(presets.len() >= 11, "{presets:?}");
        assert_eq!(
            presets
                .iter()
                .take(3)
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            vec!["scarlix-dev", "scarlix-gaming", "scarlix-family-focus"]
        );
        assert!(presets.iter().take(3).all(|p| p.featured));
        assert_eq!(
            builtin_preset("scarlix-dev").unwrap().palette_id,
            "violet-night"
        );
        assert_eq!(
            builtin_preset("scarlix-gaming").unwrap().compositor,
            "hyprland"
        );
        assert_eq!(
            builtin_preset("scarlix-family-focus").unwrap().palette_id,
            "forest-mist"
        );
        assert!(builtin_preset("cozy-top").is_some());
        assert!(builtin_preset("forest-mist").is_some());
        assert!(builtin_preset("nope").is_none());
    }

    #[test]
    fn apply_refuses_overwrite_then_undoes() {
        let dir = temp_dir("apply");
        let report = apply_builtin_preset("forest-mist", &dir, false).unwrap();
        assert_eq!(report.files.len(), 4);
        assert!(dir.join("rice/rice.json").is_file());
        // Second run without approval refuses and changes nothing.
        let before = fs::read(dir.join("README.md")).unwrap();
        let err = apply_builtin_preset("forest-mist", &dir, false).unwrap_err();
        assert_eq!(err.code, "PRESET_OVERWRITE_REFUSED");
        assert_eq!(fs::read(dir.join("README.md")).unwrap(), before);
        // With approval it applies transactionally.
        let report = apply_builtin_preset("ember-dusk", &dir, true).unwrap();
        assert!(!report.overwritten.is_empty());
        // Undo restores the previous preset files.
        undo_last_transaction(&dir).unwrap();
        assert_eq!(fs::read(dir.join("README.md")).unwrap(), before);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_preset_lists_known_ids() {
        let dir = temp_dir("unknown");
        let err = apply_builtin_preset("nope", &dir, false).unwrap_err();
        assert_eq!(err.code, "PRESET_UNKNOWN");
        assert!(err.message.contains("cozy-top"));
        let _ = fs::remove_dir_all(&dir);
    }
}
