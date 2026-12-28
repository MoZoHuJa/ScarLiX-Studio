//! Permission vocabulary (guide section 15.3). Widgets and plugins
//! may declare only permissions from this list; the host enforces
//! them, a declaration is never trusted as enforcement. Descriptions
//! feed the permissions viewer in the UI from one source of truth.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionInfo {
    pub id: String,
    pub description: String,
}

const VOCABULARY: &[(&str, &str)] = &[
    (
        "filesystem.project.read",
        "Read files inside the project directory",
    ),
    (
        "filesystem.project.write",
        "Write files inside the project directory",
    ),
    (
        "filesystem.export.write",
        "Write export output to a user-chosen directory",
    ),
    (
        "filesystem.target-config.read",
        "Read the target desktop configuration",
    ),
    (
        "filesystem.target-config.write",
        "Modify the target desktop configuration",
    ),
    (
        "system.metrics.read",
        "Read system metrics such as CPU, memory, GPU, network and battery",
    ),
    ("network.http", "Make HTTP network requests"),
    (
        "docker.containers.read",
        "Read Docker container state via the local backend (read-only socket)",
    ),
    (
        "process.spawn.allowlisted",
        "Spawn allowlisted helper processes with fixed arguments",
    ),
    (
        "desktop.target.detect",
        "Detect the installed desktop target and its version",
    ),
    (
        "desktop.target.preview",
        "Use the target's documented preview mechanism",
    ),
];

pub fn known_permissions() -> Vec<PermissionInfo> {
    VOCABULARY
        .iter()
        .map(|(id, description)| PermissionInfo {
            id: id.to_string(),
            description: description.to_string(),
        })
        .collect()
}

pub fn is_known_permission(id: &str) -> bool {
    VOCABULARY.iter().any(|(known, _)| *known == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vocabulary_is_unique_and_known() {
        let perms = known_permissions();
        assert_eq!(perms.len(), 11);
        assert!(is_known_permission("system.metrics.read"));
        assert!(!is_known_permission("root.everything"));
    }
}
