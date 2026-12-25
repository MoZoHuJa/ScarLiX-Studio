//! Multi-shell plugin core + adapter support matrix (Milestone L2).
//!
//! One universal plugin/widget core, many shell hosts: a plugin
//! declares the capabilities it needs once, and each adapter's
//! [`CapabilityReport`] decides — per shell, per capability — whether
//! it runs natively, adapted, partially, not at all, or whether nobody
//! knows yet. The matrix is the same data rendered as a table; it is
//! never collapsed into one percentage (guide section 11.2).

use scarlix_core::shell::ShellDescriptor;
use serde::Serialize;

use crate::capability::{CapabilityReport, KNOWN_CAPABILITIES};
use crate::compatibility::CompatibilityStatus;
use crate::DesktopAdapter;

/// One row of the support matrix: a capability across all adapters.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixRow {
    pub capability_id: String,
    /// adapter id -> status, in registry order.
    pub cells: Vec<MatrixCell>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixCell {
    pub adapter_id: String,
    pub status: CompatibilityStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportMatrix {
    pub adapter_ids: Vec<String>,
    pub rows: Vec<MatrixRow>,
}

/// Build the capability × adapter matrix from live capability reports.
/// Capabilities nobody declares still appear, as `unknown` — an empty
/// cell would look like a claim.
pub fn support_matrix(adapters: &[&dyn DesktopAdapter]) -> SupportMatrix {
    let reports: Vec<CapabilityReport> = adapters.iter().map(|a| a.capabilities()).collect();
    let adapter_ids: Vec<String> = reports.iter().map(|r| r.adapter_id.clone()).collect();
    let rows = KNOWN_CAPABILITIES
        .iter()
        .map(|capability_id| MatrixRow {
            capability_id: capability_id.to_string(),
            cells: reports
                .iter()
                .map(|report| {
                    let found = report.capabilities.iter().find(|c| c.id == *capability_id);
                    MatrixCell {
                        adapter_id: report.adapter_id.clone(),
                        status: found
                            .map(|c| c.status)
                            .unwrap_or(CompatibilityStatus::Unknown),
                        note: found.and_then(|c| c.note.clone()),
                    }
                })
                .collect(),
        })
        .collect();
    SupportMatrix { adapter_ids, rows }
}

/// A universal plugin's declared needs, host-independent.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginCoreNeeds {
    pub plugin_id: String,
    /// Capability ids from [`KNOWN_CAPABILITIES`].
    pub required_capabilities: Vec<String>,
    pub optional_capabilities: Vec<String>,
}

/// Per-shell verdict for one universal plugin.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginHostAssessment {
    pub adapter_id: String,
    /// Worst required-capability status wins; optional gaps only warn.
    pub status: CompatibilityStatus,
    pub findings: Vec<String>,
}

fn rank(status: CompatibilityStatus) -> u8 {
    match status {
        CompatibilityStatus::Native => 0,
        CompatibilityStatus::Adapted => 1,
        CompatibilityStatus::Partial => 2,
        CompatibilityStatus::Unknown => 3,
        CompatibilityStatus::Unsupported => 4,
    }
}

/// Assess one universal plugin against every shell host. Unknown
/// capability ids in the plugin's needs are reported, not ignored.
pub fn assess_plugin_hosts(
    needs: &PluginCoreNeeds,
    adapters: &[&dyn DesktopAdapter],
) -> Vec<PluginHostAssessment> {
    adapters
        .iter()
        .map(|adapter| {
            let report = adapter.capabilities();
            let mut status = CompatibilityStatus::Native;
            let mut findings = Vec::new();
            for capability in &needs.required_capabilities {
                if !KNOWN_CAPABILITIES.contains(&capability.as_str()) {
                    findings.push(format!("plugin requires unknown capability {capability:?}"));
                    if rank(CompatibilityStatus::Unknown) > rank(status) {
                        status = CompatibilityStatus::Unknown;
                    }
                    continue;
                }
                let found = report.status_of(capability);
                if rank(found) > rank(status) {
                    status = found;
                }
                if found != CompatibilityStatus::Native {
                    findings.push(format!("required {capability}: {found:?}"));
                }
            }
            for capability in &needs.optional_capabilities {
                let found = report.status_of(capability);
                if found == CompatibilityStatus::Unsupported
                    || found == CompatibilityStatus::Unknown
                {
                    findings.push(format!(
                        "optional {capability} unavailable here ({found:?}); plugin must degrade"
                    ));
                }
            }
            PluginHostAssessment {
                adapter_id: report.adapter_id,
                status,
                findings,
            }
        })
        .collect()
}

/// Shell descriptors the host can switch between, with the adapter
/// that owns each. Adapters without a verified runtime simply do not
/// appear — the picker never offers a guessed shell.
pub fn switchable_shells(descriptors: &[ShellDescriptor]) -> Vec<ShellDescriptor> {
    descriptors
        .iter()
        .filter(|d| d.switchable() && d.validate().is_empty())
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::CapabilitySupport;
    use crate::compatibility::CompatibilityReport;
    use crate::manifest::AdapterManifest;
    use crate::{EnvironmentInfo, ProjectInput};
    use scarlix_core::theme_engine::ExportPlan;
    use scarlix_core::ProjectError;
    use std::path::Path;

    struct StubAdapter {
        id: &'static str,
        caps: Vec<(&'static str, CompatibilityStatus)>,
    }

    impl DesktopAdapter for StubAdapter {
        fn manifest(&self) -> AdapterManifest {
            serde_json::from_value(serde_json::json!({
                "manifestVersion": "1.0.0",
                "id": self.id,
                "name": self.id,
                "version": "0.1.0",
                "sdkCompatibility": ">=1.0.0 <2.0.0",
                "entrypoint": {"kind": "builtin", "module": "stub"}
            }))
            .unwrap()
        }
        fn detect_environment(&self) -> EnvironmentInfo {
            EnvironmentInfo {
                adapter_id: self.id.into(),
                target_id: "stub".into(),
                installed: None,
                version: None,
                version_tested: false,
                support_status: "unknown".into(),
                warning: None,
                details: vec![],
            }
        }
        fn capabilities(&self) -> CapabilityReport {
            CapabilityReport {
                adapter_id: self.id.into(),
                capabilities: self
                    .caps
                    .iter()
                    .map(|(id, status)| CapabilitySupport::new(id, *status, Some("fixture")))
                    .collect(),
            }
        }
        fn validate_project(&self, _input: &ProjectInput<'_>) -> CompatibilityReport {
            CompatibilityReport {
                adapter_id: self.id.into(),
                target_id: "stub".into(),
                target_version: None,
                findings: vec![],
            }
        }
        fn plan_export(
            &self,
            _input: &ProjectInput<'_>,
            _dest_dir: &Path,
        ) -> Result<ExportPlan, ProjectError> {
            Err(ProjectError::new("STUB", "no export"))
        }
    }

    #[test]
    fn matrix_covers_every_capability_with_unknown_default() {
        let a = StubAdapter {
            id: "scarlix.a",
            caps: vec![("theme.colors", CompatibilityStatus::Native)],
        };
        let b = StubAdapter {
            id: "scarlix.b",
            caps: vec![],
        };
        let matrix = support_matrix(&[&a, &b]);
        assert_eq!(matrix.rows.len(), KNOWN_CAPABILITIES.len());
        let colors = matrix
            .rows
            .iter()
            .find(|r| r.capability_id == "theme.colors")
            .unwrap();
        assert_eq!(colors.cells[0].status, CompatibilityStatus::Native);
        assert_eq!(colors.cells[1].status, CompatibilityStatus::Unknown);
    }

    #[test]
    fn plugin_assessment_worst_required_wins() {
        let a = StubAdapter {
            id: "scarlix.a",
            caps: vec![
                ("widget.static", CompatibilityStatus::Adapted),
                ("plugin.network-access", CompatibilityStatus::Unsupported),
            ],
        };
        let needs = PluginCoreNeeds {
            plugin_id: "dev.example.clock".into(),
            required_capabilities: vec!["widget.static".into()],
            optional_capabilities: vec!["plugin.network-access".into()],
        };
        let assessed = assess_plugin_hosts(&needs, &[&a]);
        assert_eq!(assessed[0].status, CompatibilityStatus::Adapted);
        assert!(assessed[0].findings.iter().any(|f| f.contains("degrade")));

        let needs = PluginCoreNeeds {
            required_capabilities: vec!["plugin.network-access".into(), "bogus.cap".into()],
            ..needs
        };
        let assessed = assess_plugin_hosts(&needs, &[&a]);
        assert_eq!(assessed[0].status, CompatibilityStatus::Unsupported);
        assert!(assessed[0]
            .findings
            .iter()
            .any(|f| f.contains("unknown capability")));
    }
}
