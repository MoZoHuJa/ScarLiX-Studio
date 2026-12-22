//! Compatibility status model and report (guide sections 7.3, 11.3).
//! Every non-native mapping carries a reason; a report is a list of
//! per-feature findings, never a single misleading percentage.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompatibilityStatus {
    /// Maps directly to native target functionality.
    Native,
    /// Translated with a documented equivalent.
    Adapted,
    /// Only part of the feature can be represented.
    Partial,
    /// No safe or meaningful equivalent on the target.
    Unsupported,
    /// The adapter cannot determine support.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
    Security,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibilityFinding {
    /// Stable finding id, e.g. `noctalia.colors.success`.
    pub id: String,
    /// Feature path in the SUDP project, e.g. `colors.success`.
    pub feature_path: String,
    pub status: CompatibilityStatus,
    pub severity: Severity,
    pub explanation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_fallback: Option<String>,
    pub user_action_required: bool,
}

impl CompatibilityFinding {
    pub fn new(
        id: &str,
        feature_path: &str,
        status: CompatibilityStatus,
        explanation: impl Into<String>,
    ) -> Self {
        let severity = match status {
            CompatibilityStatus::Native | CompatibilityStatus::Adapted => Severity::Info,
            CompatibilityStatus::Partial | CompatibilityStatus::Unknown => Severity::Warning,
            CompatibilityStatus::Unsupported => Severity::Warning,
        };
        Self {
            id: id.to_string(),
            feature_path: feature_path.to_string(),
            status,
            severity,
            explanation: explanation.into(),
            suggested_fallback: None,
            user_action_required: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibilityReport {
    pub adapter_id: String,
    pub target_id: String,
    /// Detected/tested target version the report refers to, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_version: Option<String>,
    pub findings: Vec<CompatibilityFinding>,
}

impl CompatibilityReport {
    pub fn count(&self, status: CompatibilityStatus) -> usize {
        self.findings.iter().filter(|f| f.status == status).count()
    }
}
