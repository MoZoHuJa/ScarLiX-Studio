//! Target capability / degradation matrix (Milestone X).
//!
//! One honest table for every export target: what the target can
//! actually do with a rice (canvas zoom, glass blur, morph
//! surfaces, live widgets, …) and how a feature degrades when it
//! cannot. The editor renders this matrix and, for a concrete
//! rice, the per-target degradation list — Studio never promises
//! zoom or blur on a target that cannot deliver it.
//!
//! Support levels mirror the adapter capability vocabulary:
//! `supported` (generated and verified), `partial` (generated
//! with a named limit), `unsupported` (the target cannot do it;
//! the feature degrades as described), `unknown` (format not
//! verified yet; nothing is generated for that cell).

use serde::{Deserialize, Serialize};

use crate::rice::RiceProject;

/// Capability ids, in matrix column order.
pub const CAPABILITIES: &[&str] = &[
    "theme.colors",
    "bar.layout",
    "desktop.widgets",
    "live.widgets",
    "canvas.zoom",
    "glass.blur",
    "glass.tint",
    "motion",
    "morph.surfaces",
    "window.rules",
    "keybinds",
    "minimize.toast",
    "scenes",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Support {
    Supported,
    Partial,
    Unsupported,
    Unknown,
}

impl Support {
    pub fn as_str(&self) -> &'static str {
        match self {
            Support::Supported => "supported",
            Support::Partial => "partial",
            Support::Unsupported => "unsupported",
            Support::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityCell {
    pub capability: String,
    pub support: Support,
    /// How the feature degrades on this target (empty when fully
    /// supported).
    pub degradation: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetCapabilities {
    pub id: String,
    pub label: String,
    /// `shell`, `compositor`, `theme` or `universal`.
    pub kind: String,
    /// Overall rice-export status: supported / partial / unknown.
    pub status: String,
    pub note: String,
    pub cells: Vec<CapabilityCell>,
}

impl TargetCapabilities {
    pub fn cell(&self, capability: &str) -> Option<&CapabilityCell> {
        self.cells.iter().find(|c| c.capability == capability)
    }
}

fn cell(capability: &str, support: Support, degradation: &str) -> CapabilityCell {
    CapabilityCell {
        capability: capability.into(),
        support,
        degradation: degradation.into(),
    }
}

use Support::{Partial, Supported, Unknown, Unsupported};

/// The full matrix. Every target carries every capability cell;
/// a missing cell would be a silent promise, so tests pin the
/// shape.
pub fn target_capabilities() -> Vec<TargetCapabilities> {
    vec![
        TargetCapabilities {
            id: "noctalia".into(),
            label: "Noctalia 5.8.0 (shell)".into(),
            kind: "shell".into(),
            status: "supported".into(),
            note: "Bar + desktop/lock widgets + palette, verified against the installed 5.8.0.".into(),
            cells: vec![
                cell("theme.colors", Supported, ""),
                cell("bar.layout", Supported, ""),
                cell("desktop.widgets", Supported, ""),
                cell("live.widgets", Partial, "Noctalia's own widgets show live data; Studio live-widget kinds map to the closest Noctalia widget."),
                cell("canvas.zoom", Unsupported, "Canvas layout exports as bar/widget positions; live windows do not zoom (editor zoom is not desktop zoom)."),
                cell("glass.blur", Unknown, "Compositor background-effect for layer-shell is unverified on hugox; glass exports as tint + opacity until proven."),
                cell("glass.tint", Partial, "Tint/opacity map to palette + bar opacity; rim/noise/glow have no Noctalia key and stay in the rice."),
                cell("motion", Unknown, "No verified Noctalia animation keys in Studio yet; motion tokens stay in the rice."),
                cell("morph.surfaces", Unknown, "Noctalia morph API unverified; surfaces export as static bar/widget layout."),
                cell("window.rules", Unsupported, "Window rules belong to the compositor layer."),
                cell("keybinds", Unsupported, "Keybinds belong to the compositor layer."),
                cell("minimize.toast", Partial, "Minimize-to-toast needs the niri toast layer (see niri target); Noctalia alone does not provide it."),
                cell("scenes", Partial, "A scene exports as one rice state; switching scenes live is not generated."),
            ],
        },
        TargetCapabilities {
            id: "niri".into(),
            label: "niri 26.04 (compositor)".into(),
            kind: "compositor".into(),
            status: "supported".into(),
            note: "Keybinds, window rules and layout as a KDL include, verified offline.".into(),
            cells: vec![
                cell("theme.colors", Partial, "Focus-ring/border colours only; the shell palette belongs to the shell layer."),
                cell("bar.layout", Unsupported, "niri has no bar; the shell layer provides it."),
                cell("desktop.widgets", Unsupported, "niri has no desktop widgets; the shell layer provides them."),
                cell("live.widgets", Unsupported, "Live data belongs to the shell layer."),
                cell("canvas.zoom", Unsupported, "niri is a scrolling tiler, not a canvas compositor; canvas exports as layout + overview intent, live windows do not zoom."),
                cell("glass.blur", Unknown, "Background-effect/blur for layer-shell unverified on hugox; glass degrades to tint + opacity."),
                cell("glass.tint", Partial, "Window opacity rules carry the tint; rim/noise/glow stay in the rice."),
                cell("motion", Partial, "niri animation settings are generated for the verified vocabulary; spring tokens map to the closest easing."),
                cell("morph.surfaces", Unsupported, "Morph surfaces belong to the shell layer."),
                cell("window.rules", Supported, ""),
                cell("keybinds", Supported, ""),
                cell("minimize.toast", Partial, "Generated as a toast layer plan (window-rule + shell toast); live behaviour is owner-verified in session."),
                cell("scenes", Partial, "A scene exports as one KDL include state; live switching is not generated."),
            ],
        },
        TargetCapabilities {
            id: "hyprland".into(),
            label: "Hyprland 0.57.2 (compositor)".into(),
            kind: "compositor".into(),
            status: "partial".into(),
            note: "Lua module, offline --verify-config verified; live session owner-verified only. niri stays primary.".into(),
            cells: vec![
                cell("theme.colors", Partial, "Border/decoration colours; the shell palette belongs to the shell layer."),
                cell("bar.layout", Unsupported, "Hyprland has no bar; the shell layer provides it."),
                cell("desktop.widgets", Unsupported, "Desktop widgets belong to the shell layer."),
                cell("live.widgets", Unsupported, "Live data belongs to the shell layer."),
                cell("canvas.zoom", Unsupported, "Hyprland is not a canvas compositor; canvas exports as layout, live windows do not zoom."),
                cell("glass.blur", Partial, "Blur is generated in the Lua module (offline verified); live performance on Vega 11 is owner-verified."),
                cell("glass.tint", Partial, "Opacity/decoration carry the tint; rim/noise/glow stay in the rice."),
                cell("motion", Partial, "Animation curves/leaves generated; spring tokens map to the closest curve."),
                cell("morph.surfaces", Unsupported, "Morph surfaces belong to the shell layer."),
                cell("window.rules", Supported, ""),
                cell("keybinds", Supported, ""),
                cell("minimize.toast", Unknown, "No verified Hyprland toast path in Studio; nothing generated."),
                cell("scenes", Partial, "A scene exports as one Lua module state; live switching is not generated."),
            ],
        },
        TargetCapabilities {
            id: "caelestia".into(),
            label: "Caelestia (shell)".into(),
            kind: "shell".into(),
            status: "partial".into(),
            note: "Bar entries/status icons/appearance scales from the official example config; no version tested yet.".into(),
            cells: vec![
                cell("theme.colors", Partial, "Colours are dynamic upstream; appearance scales export, exact palette does not."),
                cell("bar.layout", Partial, "Bar entries export from the verified example keys; unmapped kinds are omitted with a warning."),
                cell("desktop.widgets", Unknown, "Desktop widget format unverified; nothing generated."),
                cell("live.widgets", Partial, "Caelestia's own status icons show live data; Studio kinds map to the closest entry."),
                cell("canvas.zoom", Unsupported, "Canvas exports as bar layout; live windows do not zoom."),
                cell("glass.blur", Unknown, "Blur keys unverified; glass degrades to tint."),
                cell("glass.tint", Partial, "Appearance scales carry part of the material; rim/noise/glow stay in the rice."),
                cell("motion", Unknown, "Animation keys unverified; motion tokens stay in the rice."),
                cell("morph.surfaces", Unknown, "Morph API unverified; surfaces export as static layout."),
                cell("window.rules", Unsupported, "Window rules belong to the compositor layer."),
                cell("keybinds", Unsupported, "Keybinds belong to the compositor layer."),
                cell("minimize.toast", Unknown, "No verified toast path; nothing generated."),
                cell("scenes", Partial, "A scene exports as one config state; live switching is not generated."),
            ],
        },
        TargetCapabilities {
            id: "waybar".into(),
            label: "Waybar 0.16.0 (bar)".into(),
            kind: "shell".into(),
            status: "partial".into(),
            note: "Bar only: config.jsonc + style.css with verified modules.".into(),
            cells: vec![
                cell("theme.colors", Supported, ""),
                cell("bar.layout", Partial, "Kinds without a Waybar module are omitted with a warning."),
                cell("desktop.widgets", Unsupported, "Waybar is a bar; desktop widgets stay in the rice."),
                cell("live.widgets", Partial, "Verified modules show live data; unmapped kinds are omitted."),
                cell("canvas.zoom", Unsupported, "Canvas exports as bar layout; live windows do not zoom."),
                cell("glass.blur", Unsupported, "Waybar cannot blur; glass degrades to tint + opacity in CSS."),
                cell("glass.tint", Partial, "CSS background/opacity carry the tint; rim/noise/glow approximate or stay in the rice."),
                cell("motion", Unsupported, "No bar animation model; motion tokens stay in the rice."),
                cell("morph.surfaces", Unsupported, "Waybar surfaces do not morph; static bar only."),
                cell("window.rules", Unsupported, "Window rules belong to the compositor layer."),
                cell("keybinds", Unsupported, "Keybinds belong to the compositor layer."),
                cell("minimize.toast", Unsupported, "Waybar has no toast layer for minimized windows."),
                cell("scenes", Partial, "A scene exports as one bar config; live switching is not generated."),
            ],
        },
        TargetCapabilities {
            id: "quickshell".into(),
            label: "ScarLiX Shell (own Quickshell)".into(),
            kind: "shell".into(),
            status: "partial".into(),
            note: "Studio-generated shell.qml (bar/launcher/notifications), lint-verified; live session owner-verified only.".into(),
            cells: vec![
                cell("theme.colors", Supported, ""),
                cell("bar.layout", Supported, ""),
                cell("desktop.widgets", Partial, "Generated desktop widgets are Studio templates; live rendering owner-verified."),
                cell("live.widgets", Partial, "Clock/battery/network/volume/CPU/RAM generated with live data; weather opt-in only."),
                cell("canvas.zoom", Unsupported, "The shell can show a zoomable overview later (Milestone Y); live windows do not zoom."),
                cell("glass.blur", Unknown, "Layer-shell background-effect unverified on hugox; glass renders as tint + opacity until proven."),
                cell("glass.tint", Supported, ""),
                cell("motion", Partial, "QML animations generated from motion tokens; spring fidelity owner-verified in session."),
                cell("morph.surfaces", Partial, "Island/hub surfaces generate as QML states; live morph owner-verified in session."),
                cell("window.rules", Unsupported, "Window rules belong to the compositor layer."),
                cell("keybinds", Unsupported, "Keybinds belong to the compositor layer."),
                cell("minimize.toast", Partial, "Toast surface can render minimized-window pills; wiring to the compositor is owner-verified."),
                cell("scenes", Partial, "Scenes export as shell states; live switching owner-verified."),
            ],
        },
        TargetCapabilities {
            id: "dms".into(),
            label: "DMS / Dux Shell".into(),
            kind: "shell".into(),
            status: "partial".into(),
            note: "Custom theme JSON + sparse config.d drop-in from official docs; barConfigs internal, never generated.".into(),
            cells: vec![
                cell("theme.colors", Partial, "17 required custom-theme colours from official docs; live rendering owner-verified."),
                cell("bar.layout", Unknown, "barConfigs is internal with no official schema; never generated from scratch."),
                cell("desktop.widgets", Unknown, "Settings schema unverified; nothing generated."),
                cell("live.widgets", Unknown, "Widget format unverified; nothing generated."),
                cell("canvas.zoom", Unsupported, "Canvas stays in the rice; live windows do not zoom."),
                cell("glass.blur", Unknown, "Settings schema unverified; glass degrades to theme colours."),
                cell("glass.tint", Partial, "Theme colours carry the tint; material tokens stay in the rice."),
                cell("motion", Unknown, "Animation keys unverified; motion tokens stay in the rice."),
                cell("morph.surfaces", Unknown, "Morph API unverified; nothing generated."),
                cell("window.rules", Unsupported, "Window rules belong to the compositor layer."),
                cell("keybinds", Unsupported, "Keybinds belong to the compositor layer."),
                cell("minimize.toast", Unknown, "No verified toast path; nothing generated."),
                cell("scenes", Partial, "A scene exports as theme + drop-in state; live switching is not generated."),
            ],
        },
        TargetCapabilities {
            id: "cosmic".into(),
            label: "COSMIC 1.12.0 (theme)".into(),
            kind: "theme".into(),
            status: "partial".into(),
            note: "Importable ThemeBuilder .ron verified from 1.12.0 sources; panel/shortcuts not generated.".into(),
            cells: vec![
                cell("theme.colors", Partial, "34-colour palette + spacing/radii in an importable .ron; activation is the user's click."),
                cell("bar.layout", Unknown, "Panel format not generated; live config is never written."),
                cell("desktop.widgets", Unsupported, "COSMIC theme import carries no desktop widgets."),
                cell("live.widgets", Unsupported, "Live data belongs to the shell layer."),
                cell("canvas.zoom", Unsupported, "Canvas stays in the rice; live windows do not zoom."),
                cell("glass.blur", Partial, "Frosted flag exports in the .ron; blur strength is COSMIC's own."),
                cell("glass.tint", Partial, "Tints export; rim/noise/glow stay in the rice."),
                cell("motion", Unknown, "Animation keys not generated; motion tokens stay in the rice."),
                cell("morph.surfaces", Unsupported, "Theme import carries no morph surfaces."),
                cell("window.rules", Unknown, "Shortcuts/rules not generated."),
                cell("keybinds", Unknown, "Shortcuts not generated."),
                cell("minimize.toast", Unknown, "No verified toast path; nothing generated."),
                cell("scenes", Partial, "A scene exports as one .ron bundle; live switching is not generated."),
            ],
        },
        TargetCapabilities {
            id: "driftwm".into(),
            label: "driftwm (canvas compositor)".into(),
            kind: "compositor".into(),
            status: "partial".into(),
            note: "Canvas compositor: the only target with real desktop zoom. Config generated only from the verified format; live test in a separate session only.".into(),
            cells: vec![
                cell("theme.colors", Partial, "Verified colour keys only; the shell palette belongs to the shell layer above it."),
                cell("bar.layout", Unsupported, "driftwm has no bar; a shell (e.g. Noctalia) runs above it."),
                cell("desktop.widgets", Unsupported, "Desktop widgets belong to the shell layer above it."),
                cell("live.widgets", Unsupported, "Live data belongs to the shell layer above it."),
                cell("canvas.zoom", Supported, ""),
                cell("glass.blur", Unknown, "Blur support unverified from docs; glass degrades to tint + opacity."),
                cell("glass.tint", Partial, "Opacity/colour keys carry the tint where verified; rim/noise/glow stay in the rice."),
                cell("motion", Partial, "Verified animation keys only; spring tokens map to the closest setting."),
                cell("morph.surfaces", Unsupported, "Morph surfaces belong to the shell layer above it."),
                cell("window.rules", Partial, "Only verified rule keys are generated; the rest stay in the rice with a warning."),
                cell("keybinds", Partial, "Only verified bind keys are generated; unmapped actions are reported, never guessed."),
                cell("minimize.toast", Unknown, "No verified toast path; nothing generated."),
                cell("scenes", Partial, "A scene exports as canvas state; live switching is not generated."),
            ],
        },
        TargetCapabilities {
            id: "mandara".into(),
            label: "Mandara (shell)".into(),
            kind: "shell".into(),
            status: "partial".into(),
            note: "TOML export only from the verified format (GPL-3.0 upstream: format/inspiration only, no code). No version tested.".into(),
            cells: vec![
                cell("theme.colors", Partial, "Verified TOML colour keys only; unmapped tokens stay in the rice."),
                cell("bar.layout", Partial, "Verified bar keys only; unmapped kinds are reported."),
                cell("desktop.widgets", Unknown, "Widget format unverified beyond documented keys; nothing guessed."),
                cell("live.widgets", Unknown, "Live-widget wiring unverified; nothing generated."),
                cell("canvas.zoom", Unsupported, "Mandara is a shell, not a canvas compositor; live windows do not zoom."),
                cell("glass.blur", Unknown, "Blur keys unverified; glass degrades to tint."),
                cell("glass.tint", Partial, "Verified colour/opacity keys carry the tint."),
                cell("motion", Unknown, "Animation keys unverified; motion tokens stay in the rice."),
                cell("morph.surfaces", Unknown, "Morph/Looks format beyond documented keys unverified; nothing guessed."),
                cell("window.rules", Unsupported, "Window rules belong to the compositor layer."),
                cell("keybinds", Unsupported, "Keybinds belong to the compositor layer."),
                cell("minimize.toast", Unknown, "No verified toast path; nothing generated."),
                cell("scenes", Partial, "A scene/Look exports as TOML state where verified; live switching is not generated."),
            ],
        },
        TargetCapabilities {
            id: "universal".into(),
            label: "Universal rice".into(),
            kind: "universal".into(),
            status: "supported".into(),
            note: "The rice model + theme tokens, target-independent. Nothing degrades: every layer round-trips.".into(),
            cells: CAPABILITIES
                .iter()
                .map(|c| cell(c, Supported, ""))
                .collect(),
        },
    ]
}

pub fn target_capabilities_for(id: &str) -> Option<TargetCapabilities> {
    target_capabilities().into_iter().find(|t| t.id == id)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Degradation {
    pub capability: String,
    pub support: Support,
    pub message: String,
}

/// Per-rice degradation list for one target: only the features
/// this rice actually uses, each with the honest outcome on the
/// target. Fully supported used features are omitted.
pub fn degradation_for(target_id: &str, rice: &RiceProject) -> Vec<Degradation> {
    let Some(target) = target_capabilities_for(target_id) else {
        return vec![Degradation {
            capability: "target".into(),
            support: Unknown,
            message: format!("unknown target {target_id:?}; nothing is generated for it"),
        }];
    };
    let mut used: Vec<&str> = vec!["theme.colors", "bar.layout"];
    if !rice.shell.desktop_widgets.is_empty() {
        used.push("desktop.widgets");
    }
    if rice
        .shell
        .bar
        .start
        .iter()
        .chain(rice.shell.bar.center.iter())
        .chain(rice.shell.bar.end.iter())
        .any(|item| !item.settings.is_empty())
    {
        used.push("live.widgets");
    }
    if rice.canvas.is_some() {
        used.push("canvas.zoom");
    }
    if let Some(material) = &rice.material {
        if material.glass.blur > 0.0 {
            used.push("glass.blur");
        }
        used.push("glass.tint");
        used.push("motion");
    }
    if let Some(morph) = &rice.morph {
        if !morph.surfaces.is_empty() {
            used.push("morph.surfaces");
        }
        if !morph.scenes.is_empty() {
            used.push("scenes");
        }
    }
    if !rice.compositor.window_rules.is_empty() {
        used.push("window.rules");
    }
    if !rice.compositor.keybinds.is_empty() {
        used.push("keybinds");
    }
    used.sort_unstable();
    used.dedup();
    used.into_iter()
        .filter_map(|capability| {
            let cell = target.cell(capability)?;
            if cell.support == Supported {
                None
            } else {
                Some(Degradation {
                    capability: capability.into(),
                    support: cell.support,
                    message: cell.degradation.clone(),
                })
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rice::rice_from_template;
    use crate::ThemeTokens;

    fn tokens() -> ThemeTokens {
        ThemeTokens::from_json(
            r##"{"schemaVersion":"1.0.0","colors":{"background":"#10131a","surface":"#171b24","surfaceElevated":"#1f2531","primary":"#8ab4ff","secondary":"#c4a7e7","accent":"#7ee0c3","text":"#e8ecf4","textMuted":"#9aa4b5","border":"#2a3040","success":"#7ee0a3","warning":"#ffd479","danger":"#ff8a8a"}}"##,
        )
        .unwrap()
    }

    #[test]
    fn matrix_is_complete_and_honest() {
        let matrix = target_capabilities();
        let ids: Vec<&str> = matrix.iter().map(|t| t.id.as_str()).collect();
        for expected in [
            "noctalia",
            "niri",
            "hyprland",
            "caelestia",
            "waybar",
            "quickshell",
            "dms",
            "cosmic",
            "driftwm",
            "mandara",
            "universal",
        ] {
            assert!(ids.contains(&expected), "missing target {expected}");
        }
        for target in &matrix {
            assert_eq!(
                target.cells.len(),
                CAPABILITIES.len(),
                "{} must carry every capability cell",
                target.id
            );
            for capability in CAPABILITIES {
                let cell = target.cell(capability).unwrap();
                if cell.support != Supported {
                    assert!(
                        !cell.degradation.is_empty(),
                        "{}/{} must name its degradation",
                        target.id,
                        capability
                    );
                }
            }
        }
        // Only the canvas compositor (and the universal model)
        // may claim real desktop zoom.
        for target in &matrix {
            let zoom = target.cell("canvas.zoom").unwrap();
            if target.id == "driftwm" || target.id == "universal" {
                assert_eq!(zoom.support, Supported, "{}", target.id);
            } else {
                assert_eq!(zoom.support, Unsupported, "{}", target.id);
            }
        }
    }

    #[test]
    fn degradation_lists_only_used_features() {
        let mut rice = rice_from_template("cozy-top", "Test", tokens()).unwrap();
        // Plain rice on its home target: nothing to degrade beyond
        // the always-used theme/bar cells that are supported.
        let home = degradation_for("noctalia", &rice);
        assert!(home.iter().all(|d| d.capability != "canvas.zoom"));
        // Add canvas + material: niri must report zoom + blur.
        rice.canvas = Some(crate::canvas::CanvasLayer {
            mode: crate::canvas::CanvasMode::Free,
            snap_grid: 8.0,
            elements: vec![],
        });
        rice.material = Some(Default::default());
        let niri = degradation_for("niri", &rice);
        assert!(niri
            .iter()
            .any(|d| d.capability == "canvas.zoom" && d.support == Unsupported));
        // driftwm keeps zoom, so it must not appear there.
        let drift = degradation_for("driftwm", &rice);
        assert!(drift.iter().all(|d| d.capability != "canvas.zoom"));
        // Unknown target is reported, never silently empty.
        let unknown = degradation_for("nope", &rice);
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].support, Unknown);
    }
}
