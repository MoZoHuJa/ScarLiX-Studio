//! Caelestia rice layout generation (Milestone R).
//!
//! Renders a universal rice into one sparse `shell.json`. Every
//! emitted key was verified from the official `caelestia-dots/shell`
//! README example configuration (main @ 6dfba12, read 2026-12-25)
//! and the installed `caelestia-shell 2.6.0` package identity on
//! the development machine (see `docs/adapters/caelestia-verification.md`):
//!
//! - `bar.entries`: ordered `{id, enabled}` list; verified ids
//!   `logo`, `workspaces`, `spacer`, `activeWindow`, `tray`,
//!   `clock`, `statusIcons`, `power`.
//! - `bar.statusIcons`: ordered `{id, enabled}` list; verified ids
//!   `lockStatus`, `audio`, `microphone`, `kbLayout`, `network`,
//!   `bluetooth`, `battery`.
//! - `bar.persistent`, `appearance.rounding/spacing/padding.scale`,
//!   `appearance.font.scale/clock/workspaces` (already used by the
//!   theme export).
//!
//! Lane mapping: Caelestia has one ordered entry list, so the
//! universal start/center/end lanes are joined with `spacer`
//! entries. Status kinds (volume/network/bluetooth/battery/
//! keyboard layout/lock keys) collapse into the single
//! `statusIcons` entry plus the `bar.statusIcons` list, exactly
//! where upstream puts them. Kinds with no verified entry id are
//! omitted with a plan warning, never invented. Colors stay
//! dynamic upstream (wallpaper scheme) and are not exported. No
//! Caelestia version is claimed as tested: the shell was not run
//! in a live session by Studio, so support stays `unknown` and
//! installation is a manual merge into `~/.config/caelestia/`.

use std::path::Path;

use scarlix_adapter_sdk::Provenance;
use scarlix_core::rice::RiceProject;
use scarlix_core::theme_engine::{
    adapter_export_manifest_json_ext, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use scarlix_core::{ProjectError, ProjectManifest};

use crate::{shell_json, ADAPTER_ID, ADAPTER_VERSION};

pub const RICE_CONFIG_PATH: &str = "caelestia/shell.json";

/// Universal kind -> verified Caelestia bar entry id.
pub fn caelestia_entry(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "launcher" => "logo",
        "workspaces" => "workspaces",
        "spacer" => "spacer",
        "active_window" => "activeWindow",
        "tray" => "tray",
        "clock" | "date" => "clock",
        "session" => "power",
        _ => return None,
    })
}

/// Universal kind -> verified Caelestia status icon id.
pub fn caelestia_status_icon(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "volume" | "output_volume" => "audio",
        "input_volume" => "microphone",
        "network" => "network",
        "bluetooth" => "bluetooth",
        "battery" => "battery",
        "keyboard_layout" => "kbLayout",
        "lock_keys" => "lockStatus",
        _ => return None,
    })
}

/// Render the sparse Caelestia `shell.json` for a rice. Returns the
/// content plus universal kinds omitted for lack of a verified id.
pub fn render_caelestia_rice_json(rice: &RiceProject) -> (String, Vec<String>) {
    // Start from the verified theme mapping, then add the bar.
    let base = shell_json(&rice.theme.tokens, rice.shell.bar.enabled);
    let mut root: serde_json::Value =
        serde_json::from_str(&base).expect("shell_json renders valid JSON");
    let mut omitted = Vec::new();
    let mut entries: Vec<serde_json::Value> = Vec::new();
    let mut status_icons: Vec<serde_json::Value> = Vec::new();
    let mut status_entry_placed = false;

    for (lane_index, items) in [
        &rice.shell.bar.start,
        &rice.shell.bar.center,
        &rice.shell.bar.end,
    ]
    .into_iter()
    .enumerate()
    {
        if lane_index > 0
            && entries
                .last()
                .and_then(|e| e.get("id"))
                .and_then(|v| v.as_str())
                != Some("spacer")
        {
            entries.push(serde_json::json!({ "id": "spacer", "enabled": true }));
        }
        for item in items {
            if let Some(entry) = caelestia_entry(&item.kind) {
                entries.push(serde_json::json!({ "id": entry, "enabled": item.enabled }));
            } else if let Some(icon) = caelestia_status_icon(&item.kind) {
                if !status_icons
                    .iter()
                    .any(|e| e.get("id").and_then(|v| v.as_str()) == Some(icon))
                {
                    status_icons.push(serde_json::json!({ "id": icon, "enabled": item.enabled }));
                }
                if !status_entry_placed {
                    entries.push(serde_json::json!({ "id": "statusIcons", "enabled": true }));
                    status_entry_placed = true;
                }
            } else {
                omitted.push(item.kind.clone());
            }
        }
    }

    let bar = root
        .as_object_mut()
        .expect("shell_json root object")
        .entry("bar")
        .or_insert_with(|| serde_json::json!({}));
    if let Some(bar) = bar.as_object_mut() {
        bar.insert(
            "persistent".into(),
            serde_json::json!(rice.shell.bar.enabled),
        );
        if !entries.is_empty() {
            bar.insert("entries".into(), serde_json::Value::Array(entries));
        }
        if !status_icons.is_empty() {
            bar.insert("statusIcons".into(), serde_json::Value::Array(status_icons));
        }
    }
    let mut text = serde_json::to_string_pretty(&root).expect("caelestia shell.json");
    text.push('\n');
    (text, omitted)
}

pub fn validate_rice_for_caelestia(rice: &RiceProject) -> Result<(), ProjectError> {
    let issues = rice.validate();
    if issues.is_empty() {
        Ok(())
    } else {
        Err(ProjectError::invalid(issues))
    }
}

/// Plan a Caelestia rice export (sparse shell.json + universal
/// model + manifest). Installing is a manual merge; Studio never
/// writes into the live Caelestia configuration.
pub fn plan_caelestia_rice_export(
    manifest: &ProjectManifest,
    rice: &RiceProject,
    dest_dir: &Path,
) -> Result<ExportPlan, ProjectError> {
    let mut issues = manifest.validate();
    if let Err(e) = validate_rice_for_caelestia(rice) {
        issues.extend(e.issues);
    }
    if !issues.is_empty() {
        return Err(ProjectError::invalid(issues));
    }
    if dest_dir.exists() && !dest_dir.is_dir() {
        return Err(ProjectError::new(
            "EXPORT_DEST_INVALID",
            format!("{} exists and is not a directory", dest_dir.display()),
        ));
    }
    let (config_content, omitted) = render_caelestia_rice_json(rice);
    let rice_content = scarlix_core::rice::canonical_rice_json(rice);
    let provenance = Provenance::studio(ADAPTER_ID, ADAPTER_VERSION, &manifest.project.id);
    let manifest_content = adapter_export_manifest_json_ext(
        manifest,
        ADAPTER_ID,
        ADAPTER_VERSION,
        &[
            (RICE_CONFIG_PATH, &content_hash(&config_content)),
            (scarlix_core::rice::RICE_PATH, &content_hash(&rice_content)),
        ],
        Some(serde_json::to_value(&provenance).expect("provenance serializes")),
        None,
    );
    let mut warnings = vec![
        "Install manually: merge caelestia/shell.json into ~/.config/caelestia/shell.json (sparse config; keep your previous file to revert). Studio never writes into the live Caelestia configuration. No Caelestia version is tested by Studio yet — keys are verified from the official example configuration only, so check the result on your install.".to_string(),
        "Colors are not included: Caelestia derives its scheme from the wallpaper (dynamic upstream).".to_string(),
        "Bar position/form/thickness have no verified shell.json keys and are not rendered; the entry order, status icons, persistence and appearance scales are.".to_string(),
    ];
    if !omitted.is_empty() {
        let mut kinds = omitted.clone();
        kinds.sort();
        kinds.dedup();
        warnings.push(format!(
            "Omitted bar items with no verified Caelestia entry id (partial): {}.",
            kinds.join(", ")
        ));
    }
    if !rice.shell.desktop_widgets.is_empty() || !rice.shell.lock_widgets.is_empty() {
        warnings.push(
            "Desktop/lock widgets are not rendered for Caelestia (unknown format); they stay in rice/rice.json for other targets.".into(),
        );
    }
    let files = vec![
        plan_file(
            dest_dir,
            RICE_CONFIG_PATH,
            config_content,
            None,
            &mut warnings,
        )?,
        plan_file(
            dest_dir,
            scarlix_core::rice::RICE_PATH,
            rice_content,
            None,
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
            "existing files at the destination would be replaced; explicit approval is required to apply"
                .into(),
        );
    }
    Ok(ExportPlan {
        adapter_id: ADAPTER_ID.into(),
        adapter_version: ADAPTER_VERSION.into(),
        project_id: manifest.project.id.clone(),
        project_name: manifest.project.name.clone(),
        project_version: manifest.project.version.clone(),
        format_version: manifest.format_version.clone(),
        dest_dir: dest_dir.display().to_string(),
        files,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use scarlix_core::ThemeTokens;

    fn sample_rice() -> (ProjectManifest, RiceProject) {
        let manifest = ProjectManifest::from_json(
            r#"{"format":"SUDP","formatVersion":"1.0.0","project":{"id":"org.example.my-rice","name":"Cozy","version":"1.0.0","type":"rice"}}"#,
        )
        .unwrap();
        let tokens = ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap();
        let mut rice = scarlix_core::rice::rice_from_template("cozy-top", "Cozy", tokens).unwrap();
        rice.shell.target = "caelestia".into();
        (manifest, rice)
    }

    #[test]
    fn entries_join_lanes_with_spacers_and_status_icons_collapse() {
        let (_, rice) = sample_rice();
        let (text, omitted) = render_caelestia_rice_json(&rice);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let entries = value["bar"]["entries"].as_array().unwrap();
        let ids: Vec<&str> = entries.iter().map(|e| e["id"].as_str().unwrap()).collect();
        assert_eq!(ids[0], "logo");
        assert!(ids.contains(&"spacer"));
        assert!(ids.contains(&"clock"));
        assert_eq!(ids.iter().filter(|id| **id == "statusIcons").count(), 1);
        assert_eq!(ids.last(), Some(&"power"));
        let icons = value["bar"]["statusIcons"].as_array().unwrap();
        assert!(icons.iter().any(|e| e["id"] == "network"));
        assert!(icons.iter().any(|e| e["id"] == "battery"));
        // media/notifications/control-center have no verified id.
        assert!(omitted.contains(&"media".to_string()));
        assert!(!text.contains("#8ab4ff"));
        assert_eq!(text, render_caelestia_rice_json(&rice).0);
    }

    #[test]
    fn plan_warns_unknown_version_and_omitted() {
        let (manifest, rice) = sample_rice();
        let dest =
            std::env::temp_dir().join(format!("scarlix-caelestia-rice-{}", std::process::id()));
        let plan = plan_caelestia_rice_export(&manifest, &rice, &dest).unwrap();
        assert!(plan
            .files
            .iter()
            .any(|f| f.relative_path == RICE_CONFIG_PATH));
        assert!(plan
            .warnings
            .iter()
            .any(|w| w.contains("No Caelestia version is tested")));
        assert!(plan.warnings.iter().any(|w| w.contains("Omitted")));
    }
}
