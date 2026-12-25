//! Example community adapter: exports SUDP theme colors as a plain
//! JSON file. It depends only on the public Adapter SDK and the core
//! project model — copy this crate as the starting point for a real
//! third-party adapter. See README.md in this directory.

use std::path::Path;

use scarlix_adapter_sdk::capability::CapabilitySupport;
use scarlix_adapter_sdk::compatibility::{CompatibilityFinding, CompatibilityStatus};
use scarlix_adapter_sdk::manifest::{
    Entrypoint, FeatureSupport, InstallationSupport, ManifestCapabilities, TargetRef, TargetVersion,
};
use scarlix_adapter_sdk::{
    AdapterManifest, CapabilityReport, CompatibilityReport, DesktopAdapter, EnvironmentInfo,
    OptionField, OptionKind, OptionSchema, ProjectInput,
};
use scarlix_core::theme_engine::{
    adapter_export_manifest_json, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use scarlix_core::ProjectError;

pub const ADAPTER_ID: &str = "org.example.plain-json";

pub struct ExampleAdapter;

impl DesktopAdapter for ExampleAdapter {
    fn manifest(&self) -> AdapterManifest {
        AdapterManifest {
            manifest_version: "1.0.0".into(),
            id: ADAPTER_ID.into(),
            name: "Example Plain JSON Adapter".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            sdk_compatibility: ">=1.0.0 <2.0.0".into(),
            description: "Example adapter exporting theme colors as plain JSON.".into(),
            license: "MIT".into(),
            entrypoint: Entrypoint {
                kind: "builtin".into(),
                module: "example".into(),
            },
            capabilities: ManifestCapabilities {
                environment_detection: false,
                theme: FeatureSupport {
                    validate: true,
                    export: true,
                    preview: false,
                },
                widget: FeatureSupport::default(),
                plugin: FeatureSupport::default(),
                installation: InstallationSupport {
                    plan: true,
                    apply: false,
                    uninstall_plan: true,
                },
            },
            targets: vec![TargetRef {
                id: "plain-json".into(),
                version: TargetVersion::default(),
            }],
            permissions: vec!["filesystem.export.write".into()],
        }
    }

    fn detect_environment(&self) -> EnvironmentInfo {
        EnvironmentInfo {
            adapter_id: ADAPTER_ID.into(),
            target_id: "plain-json".into(),
            installed: None,
            version: None,
            version_tested: false,
            support_status: "unknown".into(),
            warning: None,
            details: vec!["plain JSON has no runtime to detect".into()],
        }
    }

    fn option_schema(&self) -> Option<OptionSchema> {
        // Milestone H2 example: one declared option is enough for
        // Studio to render a validated form with search/diff.
        Some(OptionSchema {
            adapter_id: ADAPTER_ID.into(),
            schema_version: "1.0.0".into(),
            title: "Plain JSON options".into(),
            fields: vec![OptionField::new(
                "output.pretty",
                "Output",
                "Pretty-print JSON",
                "Indent the exported theme.json for human review.",
                OptionKind::Boolean,
                serde_json::json!(true),
            )],
        })
    }

    fn capabilities(&self) -> CapabilityReport {
        use CompatibilityStatus::*;
        CapabilityReport {
            adapter_id: ADAPTER_ID.into(),
            capabilities: vec![
                CapabilitySupport::new(
                    "theme.colors",
                    Native,
                    Some("Colors are written verbatim."),
                ),
                CapabilitySupport::new(
                    "theme.typography",
                    Unsupported,
                    Some("Example exports colors only."),
                ),
                CapabilitySupport::new(
                    "theme.spacing",
                    Unsupported,
                    Some("Example exports colors only."),
                ),
                CapabilitySupport::new(
                    "install.user-scope",
                    Partial,
                    Some("Writes only to a user-chosen export directory."),
                ),
            ],
        }
    }

    fn validate_project(&self, _input: &ProjectInput<'_>) -> CompatibilityReport {
        CompatibilityReport {
            adapter_id: ADAPTER_ID.into(),
            target_id: "plain-json".into(),
            target_version: None,
            findings: vec![
                CompatibilityFinding::new(
                    "example.colors",
                    "colors",
                    CompatibilityStatus::Native,
                    "All SUDP colors are written verbatim to theme.json.",
                ),
                CompatibilityFinding::new(
                    "example.non-color-tokens",
                    "typography/shape/spacing/effects",
                    CompatibilityStatus::Unsupported,
                    "The example format carries colors only; other tokens are dropped.",
                ),
            ],
        }
    }

    fn plan_export(
        &self,
        input: &ProjectInput<'_>,
        dest_dir: &Path,
    ) -> Result<ExportPlan, ProjectError> {
        let tokens = input
            .tokens
            .ok_or_else(|| ProjectError::new("ADAPTER_NO_THEME", "project has no theme tokens"))?;
        let mut issues = input.manifest.validate();
        issues.extend(tokens.validate());
        if !issues.is_empty() {
            return Err(ProjectError::invalid(issues));
        }
        let content = {
            let value = serde_json::json!({ "colors": tokens.colors });
            let mut text = serde_json::to_string_pretty(&value).expect("colors serialize");
            text.push('\n');
            text
        };
        let hash = content_hash(&content);
        let manifest_content = adapter_export_manifest_json(
            input.manifest,
            ADAPTER_ID,
            env!("CARGO_PKG_VERSION"),
            &[("theme.json", &hash)],
        );
        let mut warnings = Vec::new();
        let files = vec![
            plan_file(dest_dir, "theme.json", content, None, &mut warnings)?,
            plan_file(
                dest_dir,
                EXPORT_MANIFEST_FILE,
                manifest_content,
                None,
                &mut warnings,
            )?,
        ];
        Ok(ExportPlan {
            adapter_id: ADAPTER_ID.into(),
            adapter_version: env!("CARGO_PKG_VERSION").into(),
            project_id: input.manifest.project.id.clone(),
            project_name: input.manifest.project.name.clone(),
            project_version: input.manifest.project.version.clone(),
            format_version: input.manifest.format_version.clone(),
            dest_dir: dest_dir.display().to_string(),
            files,
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scarlix_adapter_sdk::contract::run_contract_checks;
    use scarlix_core::{ProjectManifest, ThemeTokens};

    #[test]
    fn contract_checks_pass() {
        let manifest =
            ProjectManifest::from_json(include_str!("../../../themes/midnight/project.sudp.json"))
                .unwrap();
        let tokens =
            ThemeTokens::from_json(include_str!("../../../themes/midnight/theme/tokens.json"))
                .unwrap();
        let input = ProjectInput {
            manifest: &manifest,
            tokens: Some(&tokens),
        };
        let dest =
            std::env::temp_dir().join(format!("scarlix-example-contract-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);
        assert_eq!(
            run_contract_checks(&ExampleAdapter, &input, &dest),
            Vec::<String>::new()
        );
    }
}
