//! Capability vocabulary (guide section 11.2). Portability is
//! measured per capability, never as one broad yes/no claim.

use serde::Serialize;

use crate::compatibility::CompatibilityStatus;

/// Known capability identifiers. Adapters may declare support only
/// for identifiers from this list (contract tests enforce it).
pub const KNOWN_CAPABILITIES: &[&str] = &[
    "theme.colors",
    "theme.variant",
    "theme.typography",
    "theme.spacing",
    "theme.opacity",
    "theme.blur",
    "theme.icons",
    "widget.static",
    "widget.dynamic-data",
    "widget.refresh-control",
    "plugin.lifecycle",
    "plugin.events",
    "plugin.system-metrics",
    "plugin.network-access",
    "rice.bar-layout",
    "rice.desktop-widgets",
    "rice.compositor-keybinds",
    "rice.window-rules",
    "rice.compositor-layout",
    "preview.live",
    "install.user-scope",
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilitySupport {
    pub id: String,
    pub status: CompatibilityStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl CapabilitySupport {
    pub fn new(id: &str, status: CompatibilityStatus, note: Option<&str>) -> Self {
        Self {
            id: id.to_string(),
            status,
            note: note.map(str::to_string),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityReport {
    pub adapter_id: String,
    pub capabilities: Vec<CapabilitySupport>,
}

impl CapabilityReport {
    pub fn status_of(&self, id: &str) -> CompatibilityStatus {
        self.capabilities
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.status)
            .unwrap_or(CompatibilityStatus::Unknown)
    }
}
