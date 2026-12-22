//! Minimal, honest SUDP migration framework (guide section 6.5).
//!
//! The registry maps `from_version -> to_version` manifest migrations.
//! For format 1.0 it is intentionally empty: there is no older format
//! to migrate from and no 1.1 yet, so no fake migration exists.
//! Compatible 1.x minors pass through unchanged (unknown fields are
//! preserved by the manifest model); anything else fails loudly with
//! `UNSUPPORTED_FORMAT_VERSION` instead of being silently rewritten.

use crate::storage::ProjectError;
use crate::validate::is_semver;

/// Format version this build writes.
pub const CURRENT_FORMAT_VERSION: &str = "1.0.0";

type MigrationFn = fn(&mut serde_json::Value) -> Result<(), String>;

#[derive(Clone, Copy)]
pub struct Migration {
    pub from_version: &'static str,
    pub to_version: &'static str,
    pub apply: MigrationFn,
}

#[derive(Default, Clone)]
pub struct MigrationRegistry {
    migrations: Vec<Migration>,
}

impl MigrationRegistry {
    /// Registry shipped with the application. Empty for format 1.0.
    pub fn builtin() -> Self {
        Self::default()
    }

    pub fn register(&mut self, migration: Migration) {
        self.migrations.push(migration);
    }

    pub fn is_empty(&self) -> bool {
        self.migrations.is_empty()
    }

    fn find(&self, from_version: &str) -> Option<&Migration> {
        self.migrations
            .iter()
            .find(|m| m.from_version == from_version)
    }

    /// Bring a raw manifest JSON value to a version this build can
    /// open. Never rewrites a project on disk; migration happens in
    /// memory and only an explicit save persists it.
    pub fn migrate_to_current(
        &self,
        mut value: serde_json::Value,
    ) -> Result<serde_json::Value, ProjectError> {
        loop {
            let version = value
                .get("formatVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if version == CURRENT_FORMAT_VERSION {
                return Ok(value);
            }
            if let Some(migration) = self.find(&version) {
                (migration.apply)(&mut value).map_err(|e| {
                    ProjectError::new(
                        "MIGRATION_FAILED",
                        format!(
                            "migration {} -> {} failed: {e}",
                            migration.from_version, migration.to_version
                        ),
                    )
                })?;
                if let Some(obj) = value.as_object_mut() {
                    obj.insert(
                        "formatVersion".into(),
                        serde_json::Value::String(migration.to_version.to_string()),
                    );
                }
                continue;
            }
            // Compatible minor of the supported major: accept as-is,
            // unknown optional fields are preserved by the model.
            if is_semver(&version) && version.starts_with("1.") {
                return Ok(value);
            }
            return Err(ProjectError::new(
                "UNSUPPORTED_FORMAT_VERSION",
                format!(
                    "unsupported SUDP format version {version:?}; this build supports 1.x \
                     (writes {CURRENT_FORMAT_VERSION}) and no migration path is registered"
                ),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(version: &str) -> serde_json::Value {
        serde_json::json!({"format": "SUDP", "formatVersion": version})
    }

    #[test]
    fn builtin_registry_is_empty_for_1_0() {
        assert!(MigrationRegistry::builtin().is_empty());
    }

    #[test]
    fn current_and_compatible_minor_pass_unchanged() {
        let registry = MigrationRegistry::builtin();
        assert_eq!(
            registry.migrate_to_current(manifest("1.0.0")).unwrap(),
            manifest("1.0.0")
        );
        assert_eq!(
            registry.migrate_to_current(manifest("1.1.0")).unwrap(),
            manifest("1.1.0")
        );
    }

    #[test]
    fn unknown_version_fails_loudly() {
        let registry = MigrationRegistry::builtin();
        let err = registry.migrate_to_current(manifest("2.0.0")).unwrap_err();
        assert_eq!(err.code, "UNSUPPORTED_FORMAT_VERSION");
        let err = registry.migrate_to_current(manifest("banana")).unwrap_err();
        assert_eq!(err.code, "UNSUPPORTED_FORMAT_VERSION");
    }

    #[test]
    fn registered_migration_chain_applies() {
        // Framework test only; no such migration ships for 1.0.
        fn add_field(value: &mut serde_json::Value) -> Result<(), String> {
            value
                .as_object_mut()
                .ok_or("not an object")?
                .insert("migrated".into(), serde_json::Value::Bool(true));
            Ok(())
        }
        let mut registry = MigrationRegistry::default();
        registry.register(Migration {
            from_version: "0.9.0",
            to_version: "1.0.0",
            apply: add_field,
        });
        let migrated = registry.migrate_to_current(manifest("0.9.0")).unwrap();
        assert_eq!(migrated["formatVersion"], "1.0.0");
        assert_eq!(migrated["migrated"], true);
    }
}
