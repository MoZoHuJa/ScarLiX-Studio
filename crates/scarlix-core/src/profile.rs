//! Profile composition by domain, bundles/aspects and user keybinds
//! that survive theme/shell changes (Milestone L3).
//!
//! Model (own design; inspiration only from the analysed projects):
//!
//! - A **layer** contributes values to exactly one **domain**
//!   (appearance, bar, launcher, notifications, keybinds, wallpaper,
//!   widgets, plugins, session). Composition is per domain and per
//!   key: higher `priority` wins, ties with different values are
//!   reported as conflicts instead of silently picking one, and every
//!   composed key carries provenance (which layer supplied it).
//! - An **aspect** is a named set of layers (e.g. "quiet bar"); a
//!   **bundle** is a named set of aspects + layers (e.g. "evening").
//!   Resolving a bundle composes exactly its layers — nothing else
//!   leaks in.
//! - **Keybinds** bind chords to shell-agnostic actions
//!   ([`crate::shell::ShellAction`]) with an origin. User keybinds
//!   always win over theme/shell defaults and are never rewritten by a
//!   theme or shell change: [`apply_appearance_change`] replaces only
//!   the appearance domain and proves the keybind domain is untouched.
//! - Writing a composed profile out goes through the existing
//!   transactional export pipeline ([`plan_profile_export`] →
//!   `ExportPlan`); this module never writes into a foreign shell's
//!   live config.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::shell::ShellAction;
use crate::storage::ProjectError;
use crate::theme_engine::{adapter_export_manifest_json, content_hash, plan_file, ExportPlan};
use crate::validate::ValidationError;
use crate::ProjectManifest;

/// Profile domains. Composition, conflicts and provenance are tracked
/// per domain so a theme change cannot reach into keybinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProfileDomain {
    Appearance,
    Bar,
    Launcher,
    Notifications,
    Keybinds,
    Wallpaper,
    Widgets,
    Plugins,
    Session,
}

impl ProfileDomain {
    pub fn id(self) -> &'static str {
        match self {
            ProfileDomain::Appearance => "appearance",
            ProfileDomain::Bar => "bar",
            ProfileDomain::Launcher => "launcher",
            ProfileDomain::Notifications => "notifications",
            ProfileDomain::Keybinds => "keybinds",
            ProfileDomain::Wallpaper => "wallpaper",
            ProfileDomain::Widgets => "widgets",
            ProfileDomain::Plugins => "plugins",
            ProfileDomain::Session => "session",
        }
    }

    pub fn all() -> &'static [ProfileDomain] {
        use ProfileDomain::*;
        &[
            Appearance,
            Bar,
            Launcher,
            Notifications,
            Keybinds,
            Wallpaper,
            Widgets,
            Plugins,
            Session,
        ]
    }
}

/// One layer of profile values for one domain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileLayer {
    pub id: String,
    pub name: String,
    pub domain: ProfileDomain,
    /// Higher wins per key. User layers should use a high priority;
    /// theme/shell defaults a low one.
    pub priority: i32,
    pub values: BTreeMap<String, serde_json::Value>,
}

/// A named set of layers that belong together (one concern).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Aspect {
    pub id: String,
    pub name: String,
    pub layer_ids: Vec<String>,
}

/// A named set of aspects (plus optional direct layers): a whole
/// desktop mood the user can apply as one decision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bundle {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub aspect_ids: Vec<String>,
    #[serde(default)]
    pub layer_ids: Vec<String>,
}

/// Where a composed value came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provenance {
    pub layer_id: String,
    pub priority: i32,
}

/// Same-priority disagreement on one key. Composition keeps the first
/// layer in input order and reports the conflict — never silent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileConflict {
    pub domain: ProfileDomain,
    pub key: String,
    pub kept_layer_id: String,
    pub rejected_layer_id: String,
    pub priority: i32,
}

/// The result of composing layers: values + provenance per domain.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposedProfile {
    /// domain id -> key -> value
    pub domains: BTreeMap<String, BTreeMap<String, serde_json::Value>>,
    /// "domain.key" -> provenance
    pub provenance: BTreeMap<String, Provenance>,
    pub conflicts: Vec<ProfileConflict>,
    /// Layer ids that contributed at least one winning key.
    pub contributing_layers: Vec<String>,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub fn validate_layers(layers: &[ProfileLayer]) -> Vec<ValidationError> {
    let mut errors = Vec::new();
    let mut seen = Vec::new();
    for layer in layers {
        if !valid_id(&layer.id) {
            errors.push(ValidationError::new(
                "layer.id",
                format!("invalid layer id {:?}", layer.id),
            ));
        }
        if seen.contains(&layer.id) {
            errors.push(ValidationError::new(
                "layer.id",
                format!("duplicate layer id {:?}", layer.id),
            ));
        }
        seen.push(layer.id.clone());
        for key in layer.values.keys() {
            if key.is_empty() || key.contains(char::is_whitespace) {
                errors.push(ValidationError::new(
                    "layer.values",
                    format!("invalid key {key:?} in layer {}", layer.id),
                ));
            }
        }
    }
    errors
}

/// Compose layers per domain/key. Deterministic: input order breaks
/// same-priority ties (reported as conflicts when values differ).
pub fn compose_profile(layers: &[ProfileLayer]) -> ComposedProfile {
    let mut composed = ComposedProfile::default();
    // Sort by priority ascending so higher priority overwrites; stable
    // sort keeps input order within one priority.
    let mut ordered: Vec<&ProfileLayer> = layers.iter().collect();
    ordered.sort_by_key(|l| l.priority);
    for layer in ordered {
        let domain = composed
            .domains
            .entry(layer.domain.id().to_string())
            .or_default();
        for (key, value) in &layer.values {
            let prov_key = format!("{}.{}", layer.domain.id(), key);
            if let Some(existing) = composed.provenance.get(&prov_key) {
                if existing.priority == layer.priority && domain.get(key) != Some(value) {
                    composed.conflicts.push(ProfileConflict {
                        domain: layer.domain,
                        key: key.clone(),
                        kept_layer_id: existing.layer_id.clone(),
                        rejected_layer_id: layer.id.clone(),
                        priority: layer.priority,
                    });
                    continue;
                }
            }
            domain.insert(key.clone(), value.clone());
            composed.provenance.insert(
                prov_key,
                Provenance {
                    layer_id: layer.id.clone(),
                    priority: layer.priority,
                },
            );
        }
    }
    let mut contributing: Vec<String> = composed
        .provenance
        .values()
        .map(|p| p.layer_id.clone())
        .collect();
    contributing.sort();
    contributing.dedup();
    composed.contributing_layers = contributing;
    composed
}

/// Resolve a bundle to the exact layer set it names. Unknown aspect or
/// layer ids are errors, never silently skipped.
pub fn resolve_bundle(
    bundle: &Bundle,
    aspects: &[Aspect],
    layers: &[ProfileLayer],
) -> Result<Vec<ProfileLayer>, ProjectError> {
    let layer_errors = validate_layers(layers);
    if !layer_errors.is_empty() {
        return Err(ProjectError::invalid(layer_errors));
    }
    let mut ids: Vec<String> = Vec::new();
    for aspect_id in &bundle.aspect_ids {
        let aspect = aspects.iter().find(|a| &a.id == aspect_id).ok_or_else(|| {
            ProjectError::new(
                "PROFILE_UNKNOWN_ASPECT",
                format!(
                    "bundle {} references unknown aspect {aspect_id:?}",
                    bundle.id
                ),
            )
        })?;
        for layer_id in &aspect.layer_ids {
            if !ids.contains(layer_id) {
                ids.push(layer_id.clone());
            }
        }
    }
    for layer_id in &bundle.layer_ids {
        if !ids.contains(layer_id) {
            ids.push(layer_id.clone());
        }
    }
    let mut resolved = Vec::new();
    for id in &ids {
        let layer = layers.iter().find(|l| &l.id == id).ok_or_else(|| {
            ProjectError::new(
                "PROFILE_UNKNOWN_LAYER",
                format!("bundle {} references unknown layer {id:?}", bundle.id),
            )
        })?;
        resolved.push(layer.clone());
    }
    Ok(resolved)
}

/// Who a keybind came from. User binds are sacred: theme and shell
/// changes must preserve them verbatim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeybindOrigin {
    User,
    Theme,
    ShellDefault,
}

/// One chord -> shell-agnostic action binding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Keybind {
    /// e.g. `Mod+Space`, `Mod+Shift+Q`, `XF86AudioRaiseVolume`.
    pub chord: String,
    pub action: ShellAction,
    pub origin: KeybindOrigin,
}

impl Keybind {
    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        let chord = self.chord.trim();
        if chord.is_empty()
            || chord.starts_with('+')
            || chord.ends_with('+')
            || chord.contains("++")
            || chord.chars().any(char::is_whitespace)
        {
            errors.push(ValidationError::new(
                "keybind.chord",
                format!("invalid chord {:?}", self.chord),
            ));
        }
        errors
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeybindMergeReport {
    /// Effective binds after the merge (user binds first, then the
    /// incoming ones that did not collide).
    pub effective: Vec<Keybind>,
    /// User chords preserved against an incoming bind for the same chord.
    pub preserved_user_chords: Vec<String>,
    /// Incoming binds dropped because a user bind owns the chord.
    pub shadowed_incoming: Vec<Keybind>,
    /// Duplicate chords inside the user set itself (first wins).
    pub duplicate_user_chords: Vec<String>,
}

/// Merge incoming (theme/shell default) keybinds under the user's.
/// A user chord always wins; the incoming bind for that chord is
/// reported as shadowed, never applied over the user's.
pub fn merge_keybinds(user: &[Keybind], incoming: &[Keybind]) -> KeybindMergeReport {
    let mut effective: Vec<Keybind> = Vec::new();
    let mut duplicate_user_chords = Vec::new();
    for bind in user {
        if effective.iter().any(|b: &Keybind| b.chord == bind.chord) {
            duplicate_user_chords.push(bind.chord.clone());
        } else {
            effective.push(bind.clone());
        }
    }
    let mut preserved_user_chords = Vec::new();
    let mut shadowed_incoming = Vec::new();
    for bind in incoming {
        if let Some(existing) = effective.iter().find(|b| b.chord == bind.chord) {
            if existing.origin == KeybindOrigin::User {
                preserved_user_chords.push(bind.chord.clone());
            }
            shadowed_incoming.push(bind.clone());
        } else {
            effective.push(bind.clone());
        }
    }
    KeybindMergeReport {
        effective,
        preserved_user_chords,
        shadowed_incoming,
        duplicate_user_chords,
    }
}

/// Replace only the appearance domain of a composed profile (a theme
/// change). Returns the new profile plus proof the keybind domain is
/// byte-identical before/after — the L3 guarantee, as data.
pub fn apply_appearance_change(
    profile: &ComposedProfile,
    appearance_layer: &ProfileLayer,
) -> Result<(ComposedProfile, bool), ProjectError> {
    if appearance_layer.domain != ProfileDomain::Appearance {
        return Err(ProjectError::new(
            "PROFILE_DOMAIN",
            format!(
                "appearance change layer {} is in domain {}, not appearance",
                appearance_layer.id,
                appearance_layer.domain.id()
            ),
        ));
    }
    let keybinds_before = profile
        .domains
        .get(ProfileDomain::Keybinds.id())
        .cloned()
        .unwrap_or_default();
    let mut next = profile.clone();
    next.domains.insert(
        ProfileDomain::Appearance.id().to_string(),
        appearance_layer.values.clone(),
    );
    next.provenance
        .retain(|key, _| !key.starts_with("appearance."));
    for key in appearance_layer.values.keys() {
        next.provenance.insert(
            format!("appearance.{key}"),
            Provenance {
                layer_id: appearance_layer.id.clone(),
                priority: appearance_layer.priority,
            },
        );
    }
    let keybinds_after = next
        .domains
        .get(ProfileDomain::Keybinds.id())
        .cloned()
        .unwrap_or_default();
    Ok((next, keybinds_before == keybinds_after))
}

/// Deterministic JSON for a composed profile (sorted keys, trailing
/// newline) — the file the transactional pipeline writes.
pub fn composed_profile_json(profile: &ComposedProfile) -> String {
    let mut text = serde_json::to_string_pretty(profile).expect("profile serializes");
    text.push('\n');
    text
}

pub fn keybinds_json(binds: &[Keybind]) -> String {
    let mut text = serde_json::to_string_pretty(binds).expect("keybinds serialize");
    text.push('\n');
    text
}

/// Plan writing a composed profile + effective keybinds into a
/// user-chosen directory through the transactional export pipeline
/// (ADR-004/006). Never writes into a foreign shell's live config;
/// installing is a separate, explicit step.
pub fn plan_profile_export(
    manifest: &ProjectManifest,
    profile: &ComposedProfile,
    keybinds: &[Keybind],
    dest_dir: &Path,
) -> Result<ExportPlan, ProjectError> {
    let mut issues = manifest.validate();
    for bind in keybinds {
        issues.extend(bind.validate());
    }
    if !issues.is_empty() {
        return Err(ProjectError::invalid(issues));
    }
    let mut warnings = Vec::new();
    if !profile.conflicts.is_empty() {
        warnings.push(format!(
            "{} same-priority conflict(s) were resolved by input order; review provenance",
            profile.conflicts.len()
        ));
    }
    let profile_text = composed_profile_json(profile);
    let keybinds_text = keybinds_json(keybinds);
    let manifest_text = adapter_export_manifest_json(
        manifest,
        "scarlix.profile",
        env!("CARGO_PKG_VERSION"),
        &[
            ("profile.json", &content_hash(&profile_text)),
            ("keybinds.json", &content_hash(&keybinds_text)),
        ],
    );
    let files = vec![
        plan_file(dest_dir, "profile.json", profile_text, None, &mut warnings)?,
        plan_file(
            dest_dir,
            "keybinds.json",
            keybinds_text,
            None,
            &mut warnings,
        )?,
        plan_file(
            dest_dir,
            crate::theme_engine::EXPORT_MANIFEST_FILE,
            manifest_text,
            None,
            &mut warnings,
        )?,
    ];
    Ok(ExportPlan {
        adapter_id: "scarlix.profile".into(),
        adapter_version: env!("CARGO_PKG_VERSION").into(),
        project_id: manifest.project.id.clone(),
        project_name: manifest.project.name.clone(),
        project_version: manifest.project.version.clone(),
        format_version: manifest.format_version.clone(),
        dest_dir: dest_dir.display().to_string(),
        files,
        warnings,
    })
}

/// Sample layers/aspects/bundle/keybinds for the UI and tests. Own
/// fixture data, no foreign config content.
pub type SampleProfile = (
    Vec<ProfileLayer>,
    Vec<Aspect>,
    Vec<Bundle>,
    Vec<Keybind>,
    Vec<Keybind>,
);

pub fn sample_profile() -> SampleProfile {
    let layer =
        |id: &str, name: &str, domain: ProfileDomain, priority: i32, values: serde_json::Value| {
            ProfileLayer {
                id: id.into(),
                name: name.into(),
                domain,
                priority,
                values: values
                    .as_object()
                    .expect("sample values are objects")
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
            }
        };
    let layers = vec![
        layer(
            "theme-midnight",
            "Midnight theme",
            ProfileDomain::Appearance,
            10,
            serde_json::json!({"variant": "dark", "accent": "primary"}),
        ),
        layer(
            "bar-quiet",
            "Quiet bar",
            ProfileDomain::Bar,
            10,
            serde_json::json!({"persistent": false, "position": "top"}),
        ),
        layer(
            "bar-user",
            "My bar tweaks",
            ProfileDomain::Bar,
            100,
            serde_json::json!({"persistent": true}),
        ),
        layer(
            "launcher-fast",
            "Fast launcher",
            ProfileDomain::Launcher,
            10,
            serde_json::json!({"fuzzy": true}),
        ),
        layer(
            "wallpaper-evening",
            "Evening wallpaper",
            ProfileDomain::Wallpaper,
            10,
            serde_json::json!({"mode": "fill"}),
        ),
    ];
    let aspects = vec![
        Aspect {
            id: "quiet-desktop".into(),
            name: "Quiet desktop".into(),
            layer_ids: vec!["bar-quiet".into(), "launcher-fast".into()],
        },
        Aspect {
            id: "evening-look".into(),
            name: "Evening look".into(),
            layer_ids: vec!["theme-midnight".into(), "wallpaper-evening".into()],
        },
    ];
    let bundles = vec![Bundle {
        id: "evening".into(),
        name: "Evening".into(),
        aspect_ids: vec!["quiet-desktop".into(), "evening-look".into()],
        layer_ids: vec!["bar-user".into()],
    }];
    let user_keybinds = vec![
        Keybind {
            chord: "Mod+Space".into(),
            action: ShellAction::ToggleLauncher,
            origin: KeybindOrigin::User,
        },
        Keybind {
            chord: "Mod+L".into(),
            action: ShellAction::LockScreen,
            origin: KeybindOrigin::User,
        },
    ];
    let shell_defaults = vec![
        Keybind {
            chord: "Mod+Space".into(),
            action: ShellAction::ToggleControlCenter,
            origin: KeybindOrigin::ShellDefault,
        },
        Keybind {
            chord: "Mod+N".into(),
            action: ShellAction::ToggleNotifications,
            origin: KeybindOrigin::ShellDefault,
        },
    ];
    (layers, aspects, bundles, user_keybinds, shell_defaults)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(
        id: &str,
        domain: ProfileDomain,
        priority: i32,
        values: serde_json::Value,
    ) -> ProfileLayer {
        ProfileLayer {
            id: id.into(),
            name: id.into(),
            domain,
            priority,
            values: values
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        }
    }

    #[test]
    fn composition_is_per_domain_with_priority_and_provenance() {
        let (layers, _, _, _, _) = sample_profile();
        let composed = compose_profile(&layers);
        // User bar layer (100) wins over quiet bar (10) for persistent,
        // but position still comes from the quiet layer.
        assert_eq!(
            composed.domains["bar"]["persistent"],
            serde_json::json!(true)
        );
        assert_eq!(
            composed.domains["bar"]["position"],
            serde_json::json!("top")
        );
        assert_eq!(composed.provenance["bar.persistent"].layer_id, "bar-user");
        assert_eq!(composed.provenance["bar.position"].layer_id, "bar-quiet");
        assert!(composed.conflicts.is_empty());
    }

    #[test]
    fn same_priority_conflict_is_reported_not_silent() {
        let layers = vec![
            layer(
                "a",
                ProfileDomain::Bar,
                10,
                serde_json::json!({"position": "top"}),
            ),
            layer(
                "b",
                ProfileDomain::Bar,
                10,
                serde_json::json!({"position": "bottom"}),
            ),
        ];
        let composed = compose_profile(&layers);
        assert_eq!(
            composed.domains["bar"]["position"],
            serde_json::json!("top")
        );
        assert_eq!(composed.conflicts.len(), 1);
        assert_eq!(composed.conflicts[0].rejected_layer_id, "b");
    }

    #[test]
    fn bundle_resolves_exactly_its_layers() {
        let (layers, aspects, bundles, _, _) = sample_profile();
        let resolved = resolve_bundle(&bundles[0], &aspects, &layers).unwrap();
        let mut ids: Vec<&str> = resolved.iter().map(|l| l.id.as_str()).collect();
        ids.sort();
        assert_eq!(
            ids,
            vec![
                "bar-quiet",
                "bar-user",
                "launcher-fast",
                "theme-midnight",
                "wallpaper-evening"
            ]
        );
        let bad = Bundle {
            id: "bad".into(),
            name: "Bad".into(),
            aspect_ids: vec!["nope".into()],
            layer_ids: vec![],
        };
        assert_eq!(
            resolve_bundle(&bad, &aspects, &layers).unwrap_err().code,
            "PROFILE_UNKNOWN_ASPECT"
        );
    }

    #[test]
    fn user_keybinds_survive_theme_and_shell_defaults() {
        let (_, _, _, user, defaults) = sample_profile();
        let report = merge_keybinds(&user, &defaults);
        let launcher = report
            .effective
            .iter()
            .find(|b| b.chord == "Mod+Space")
            .unwrap();
        assert_eq!(launcher.action, ShellAction::ToggleLauncher);
        assert_eq!(launcher.origin, KeybindOrigin::User);
        assert_eq!(report.preserved_user_chords, vec!["Mod+Space"]);
        assert_eq!(report.shadowed_incoming.len(), 1);
        // Non-colliding shell default still arrives.
        assert!(report.effective.iter().any(|b| b.chord == "Mod+N"));
    }

    #[test]
    fn appearance_change_never_touches_keybind_domain() {
        let mut layers = vec![layer(
            "keys",
            ProfileDomain::Keybinds,
            100,
            serde_json::json!({"Mod+Space": "toggle-launcher"}),
        )];
        layers.push(layer(
            "theme-a",
            ProfileDomain::Appearance,
            10,
            serde_json::json!({"variant": "dark"}),
        ));
        let composed = compose_profile(&layers);
        let theme_b = layer(
            "theme-b",
            ProfileDomain::Appearance,
            10,
            serde_json::json!({"variant": "light"}),
        );
        let (next, untouched) = apply_appearance_change(&composed, &theme_b).unwrap();
        assert!(untouched);
        assert_eq!(
            next.domains["appearance"]["variant"],
            serde_json::json!("light")
        );
        assert_eq!(
            next.domains["keybinds"]["Mod+Space"],
            serde_json::json!("toggle-launcher")
        );
        // Wrong-domain layer is refused.
        let bar = layer("bar", ProfileDomain::Bar, 10, serde_json::json!({}));
        assert!(apply_appearance_change(&composed, &bar).is_err());
    }

    #[test]
    fn keybind_validation_and_duplicates() {
        let bad = Keybind {
            chord: "Mod + Space".into(),
            action: ShellAction::ToggleLauncher,
            origin: KeybindOrigin::User,
        };
        assert!(!bad.validate().is_empty());
        let dup = vec![
            Keybind {
                chord: "Mod+Q".into(),
                action: ShellAction::LockScreen,
                origin: KeybindOrigin::User,
            },
            Keybind {
                chord: "Mod+Q".into(),
                action: ShellAction::Screenshot,
                origin: KeybindOrigin::User,
            },
        ];
        let report = merge_keybinds(&dup, &[]);
        assert_eq!(report.effective.len(), 1);
        assert_eq!(report.duplicate_user_chords, vec!["Mod+Q"]);
    }

    #[test]
    fn profile_export_plan_is_deterministic_and_writes_nothing() {
        let manifest = ProjectManifest::from_json(
            r#"{"format":"SUDP","formatVersion":"1.0.0","project":{"id":"dev.example.evening","name":"Evening","version":"0.1.0","type":"theme"}}"#,
        )
        .unwrap();
        let (layers, aspects, bundles, user, defaults) = sample_profile();
        let resolved = resolve_bundle(&bundles[0], &aspects, &layers).unwrap();
        let composed = compose_profile(&resolved);
        let effective = merge_keybinds(&user, &defaults).effective;
        let dest = std::env::temp_dir().join(format!("scarlix-profile-{}", std::process::id()));
        let plan_a = plan_profile_export(&manifest, &composed, &effective, &dest).unwrap();
        let plan_b = plan_profile_export(&manifest, &composed, &effective, &dest).unwrap();
        assert_eq!(plan_a, plan_b);
        assert_eq!(plan_a.files.len(), 3);
        assert!(!dest.exists(), "planning must not write");
    }
}
