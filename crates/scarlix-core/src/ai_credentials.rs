//! OS credential store for AI API keys (point 4): the Linux Secret
//! Service (GNOME Keyring / KWallet via libsecret's `secret-tool`)
//! is the primary source, the named environment variable is the
//! fallback. Keys are written through stdin, never argv, and are
//! never returned to the UI, logged or serialized — callers only
//! learn whether a key exists.

use std::io::Write as _;
use std::process::{Command, Stdio};

use crate::ai::AiError;

pub const SERVICE_NAME: &str = "scarlix-studio";

/// Credential backend contract. The system implementation talks to
/// the Secret Service; tests use an in-memory store.
pub trait CredentialStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>, AiError>;
    fn set(&self, account: &str, secret: &str) -> Result<(), AiError>;
    fn delete(&self, account: &str) -> Result<bool, AiError>;
    fn available(&self) -> bool;
}

/// Account names become Secret Service attributes; keep them to a
/// safe identifier shape so a config cannot smuggle attributes.
pub fn validate_account(account: &str) -> Result<(), AiError> {
    let ok = !account.is_empty()
        && account.len() <= 64
        && account
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(())
    } else {
        Err(AiError::new(
            "AI_CREDENTIAL_ACCOUNT_INVALID",
            "credential account must be 1-64 chars of [A-Za-z0-9._-]",
        ))
    }
}

fn store_error(message: impl Into<String>) -> AiError {
    AiError::new("AI_CREDENTIAL_STORE", message)
}

/// Secret Service backend through `secret-tool` (libsecret). No new
/// crate dependency and no D-Bus code of our own; the secret travels
/// over stdin/stdout pipes only.
pub struct SecretServiceStore;

impl SecretServiceStore {
    fn run(&self, args: &[&str], stdin_data: Option<&str>) -> Result<(bool, String), AiError> {
        let mut child = Command::new("secret-tool")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| store_error(format!("secret-tool unavailable: {e}")))?;
        if let Some(data) = stdin_data {
            child
                .stdin
                .as_mut()
                .ok_or_else(|| store_error("secret-tool stdin unavailable"))?
                .write_all(data.as_bytes())
                .map_err(|e| store_error(format!("writing to secret-tool: {e}")))?;
        }
        let output = child
            .wait_with_output()
            .map_err(|e| store_error(format!("secret-tool failed: {e}")))?;
        Ok((
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        ))
    }
}

impl CredentialStore for SecretServiceStore {
    fn get(&self, account: &str) -> Result<Option<String>, AiError> {
        validate_account(account)?;
        let (ok, stdout) = self.run(
            &["lookup", "service", SERVICE_NAME, "account", account],
            None,
        )?;
        if !ok {
            return Ok(None);
        }
        let value = stdout.trim_end_matches(['\n', '\r']).to_string();
        Ok(if value.is_empty() { None } else { Some(value) })
    }

    fn set(&self, account: &str, secret: &str) -> Result<(), AiError> {
        validate_account(account)?;
        if secret.is_empty() || secret.len() > 4096 || secret.contains('\n') {
            return Err(store_error("secret must be 1-4096 chars, single line"));
        }
        let label = format!("ScarLiX Studio AI key ({account})");
        let (ok, _) = self.run(
            &[
                "store",
                &format!("--label={label}"),
                "service",
                SERVICE_NAME,
                "account",
                account,
            ],
            Some(secret),
        )?;
        if ok {
            Ok(())
        } else {
            Err(store_error(
                "Secret Service refused to store the key (locked keyring?)",
            ))
        }
    }

    fn delete(&self, account: &str) -> Result<bool, AiError> {
        validate_account(account)?;
        let existed = self.get(account)?.is_some();
        let (ok, _) = self.run(
            &["clear", "service", SERVICE_NAME, "account", account],
            None,
        )?;
        Ok(ok && existed)
    }

    fn available(&self) -> bool {
        Command::new("secret-tool")
            .arg("--help")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

/// Resolve a key: credential store first, environment fallback.
/// Returns the source name for status reporting, never the value.
pub fn resolve_key(
    store: &dyn CredentialStore,
    account: Option<&str>,
    env_name: Option<&str>,
) -> Result<Option<(String, &'static str)>, AiError> {
    if let Some(account) = account {
        if let Some(value) = store.get(account)? {
            return Ok(Some((value, "keyring")));
        }
    }
    if let Some(name) = env_name {
        if let Ok(value) = std::env::var(name) {
            if !value.is_empty() {
                return Ok(Some((value, "environment")));
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MemoryStore(Mutex<HashMap<String, String>>);

    impl CredentialStore for MemoryStore {
        fn get(&self, account: &str) -> Result<Option<String>, AiError> {
            validate_account(account)?;
            Ok(self.0.lock().unwrap().get(account).cloned())
        }
        fn set(&self, account: &str, secret: &str) -> Result<(), AiError> {
            validate_account(account)?;
            self.0.lock().unwrap().insert(account.into(), secret.into());
            Ok(())
        }
        fn delete(&self, account: &str) -> Result<bool, AiError> {
            validate_account(account)?;
            Ok(self.0.lock().unwrap().remove(account).is_some())
        }
        fn available(&self) -> bool {
            true
        }
    }

    #[test]
    fn account_validation_and_memory_store() {
        assert!(validate_account("cloud-openai").is_ok());
        assert!(validate_account("bad account!").is_err());
        assert!(validate_account("").is_err());
        let store = MemoryStore::default();
        assert_eq!(store.get("a").unwrap(), None);
        store.set("a", "secret-value").unwrap();
        assert_eq!(store.get("a").unwrap().as_deref(), Some("secret-value"));
        assert!(store.delete("a").unwrap());
        assert!(!store.delete("a").unwrap());
    }

    #[test]
    fn keyring_wins_over_environment_fallback() {
        let store = MemoryStore::default();
        std::env::set_var("SCARLIX_TEST_CRED_KEY", "env-value");
        let (value, source) = resolve_key(&store, Some("acct"), Some("SCARLIX_TEST_CRED_KEY"))
            .unwrap()
            .unwrap();
        assert_eq!((value.as_str(), source), ("env-value", "environment"));
        store.set("acct", "keyring-value").unwrap();
        let (value, source) = resolve_key(&store, Some("acct"), Some("SCARLIX_TEST_CRED_KEY"))
            .unwrap()
            .unwrap();
        assert_eq!((value.as_str(), source), ("keyring-value", "keyring"));
        std::env::remove_var("SCARLIX_TEST_CRED_KEY");
        assert!(resolve_key(&store, Some("missing"), None)
            .unwrap()
            .is_none());
    }
}
