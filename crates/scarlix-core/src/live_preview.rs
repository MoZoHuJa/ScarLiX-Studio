//! Live preview channel (Mandara-inspired, own code).
//!
//! Draft theme/rice changes are published to a preview state file
//! that a running shell can watch, without touching live target
//! configuration. The channel is a directory chosen by the caller
//! (default: `$XDG_STATE_HOME/scarlix-studio/preview` or
//! `~/.local/state/scarlix-studio/preview`) containing:
//!
//! - `preview.json` — current preview payload (tokens + rice
//!   summary), written atomically; watchers see whole documents.
//! - `preview.previous.json` — payload before the session started,
//!   restored by revert; absent means "no preview was active".
//! - `session.json` — session bookkeeping (started payload hash).
//!
//! Starting a session snapshots the previous payload, publishing
//! replaces `preview.json`, reverting restores the snapshot (or
//! removes the preview). Nothing here writes outside the channel
//! directory, and publishing validates tokens/rice first.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::rice::RiceProject;
use crate::storage::{atomic_write_bytes, read_string_bounded, ProjectError};
use crate::theme::ThemeTokens;
use crate::transaction::sha256_hex;

pub const PREVIEW_FORMAT: &str = "scarlix.live-preview";
pub const PREVIEW_FILE: &str = "preview.json";
pub const PREVIEW_PREVIOUS_FILE: &str = "preview.previous.json";
pub const PREVIEW_SESSION_FILE: &str = "session.json";
const MAX_PREVIEW_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePreviewPayload {
    pub format: String,
    pub format_version: String,
    /// Monotonic publish counter within the channel.
    pub revision: u64,
    pub tokens: ThemeTokens,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rice: Option<RiceProject>,
    /// Human label, e.g. the draft name. Bounded, no controls.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePreviewStatus {
    pub channel_dir: String,
    pub active: bool,
    pub session_active: bool,
    pub revision: Option<u64>,
    pub label: Option<String>,
    pub payload_hash: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PreviewSession {
    format: String,
    had_previous: bool,
    previous_hash: Option<String>,
}

/// Default channel directory from XDG state home.
pub fn default_preview_dir() -> PathBuf {
    if let Ok(state) = std::env::var("XDG_STATE_HOME") {
        if !state.trim().is_empty() {
            return PathBuf::from(state).join("scarlix-studio/preview");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".local/state/scarlix-studio/preview")
}

fn io(context: &str, e: &std::io::Error) -> ProjectError {
    ProjectError::new("IO_ERROR", format!("{context}: {e}"))
}

fn read_payload(path: &Path) -> Option<LivePreviewPayload> {
    let text = read_string_bounded(path, MAX_PREVIEW_BYTES).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn live_preview_status(channel_dir: &Path) -> LivePreviewStatus {
    let payload = read_payload(&channel_dir.join(PREVIEW_FILE));
    LivePreviewStatus {
        channel_dir: channel_dir.display().to_string(),
        active: payload.is_some(),
        session_active: channel_dir.join(PREVIEW_SESSION_FILE).is_file(),
        revision: payload.as_ref().map(|p| p.revision),
        label: payload.as_ref().map(|p| p.label.clone()),
        payload_hash: payload.as_ref().and_then(|p| {
            serde_json::to_string(p)
                .ok()
                .map(|text| sha256_hex(text.as_bytes()))
        }),
    }
}

/// Start a preview session: snapshot the current payload so revert
/// can restore exactly what the shell showed before.
pub fn live_preview_begin(channel_dir: &Path) -> Result<LivePreviewStatus, ProjectError> {
    fs::create_dir_all(channel_dir)
        .map_err(|e| io(&format!("creating {}", channel_dir.display()), &e))?;
    if channel_dir.join(PREVIEW_SESSION_FILE).is_file() {
        return Ok(live_preview_status(channel_dir));
    }
    let current = channel_dir.join(PREVIEW_FILE);
    let (had_previous, previous_hash) = if current.is_file() {
        let bytes = fs::read(&current).map_err(|e| io("reading current preview", &e))?;
        atomic_write_bytes(&channel_dir.join(PREVIEW_PREVIOUS_FILE), &bytes)?;
        (true, Some(sha256_hex(&bytes)))
    } else {
        (false, None)
    };
    let session = PreviewSession {
        format: PREVIEW_FORMAT.into(),
        had_previous,
        previous_hash,
    };
    let text = serde_json::to_string_pretty(&session)
        .map_err(|e| ProjectError::new("PREVIEW_INVALID", format!("session: {e}")))?;
    atomic_write_bytes(
        &channel_dir.join(PREVIEW_SESSION_FILE),
        format!("{text}\n").as_bytes(),
    )?;
    Ok(live_preview_status(channel_dir))
}

/// Publish draft tokens (and optionally the rice) to the channel.
/// Validates first; an invalid draft never reaches the shell.
pub fn live_preview_publish(
    channel_dir: &Path,
    tokens: &ThemeTokens,
    rice: Option<&RiceProject>,
    label: &str,
) -> Result<LivePreviewStatus, ProjectError> {
    let token_errors = tokens.validate();
    if !token_errors.is_empty() {
        return Err(ProjectError::invalid(token_errors));
    }
    if let Some(rice) = rice {
        let rice_errors = rice.validate();
        if !rice_errors.is_empty() {
            return Err(ProjectError::invalid(rice_errors));
        }
    }
    if label.chars().count() > 128 || label.chars().any(|c| c.is_control()) {
        return Err(ProjectError::new(
            "PREVIEW_INVALID",
            "label must be at most 128 characters without control characters",
        ));
    }
    live_preview_begin(channel_dir)?;
    let revision = read_payload(&channel_dir.join(PREVIEW_FILE))
        .map(|p| p.revision + 1)
        .unwrap_or(1);
    let payload = LivePreviewPayload {
        format: PREVIEW_FORMAT.into(),
        format_version: "1.0.0".into(),
        revision,
        tokens: tokens.clone(),
        rice: rice.cloned(),
        label: label.to_string(),
    };
    let text = serde_json::to_string_pretty(&payload)
        .map_err(|e| ProjectError::new("PREVIEW_INVALID", format!("payload: {e}")))?;
    atomic_write_bytes(
        &channel_dir.join(PREVIEW_FILE),
        format!("{text}\n").as_bytes(),
    )?;
    Ok(live_preview_status(channel_dir))
}

/// Revert: restore the payload from before the session, or remove
/// the preview when none was active. Ends the session.
pub fn live_preview_revert(channel_dir: &Path) -> Result<LivePreviewStatus, ProjectError> {
    let session_path = channel_dir.join(PREVIEW_SESSION_FILE);
    let session: Option<PreviewSession> = read_string_bounded(&session_path, MAX_PREVIEW_BYTES)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    let previous = channel_dir.join(PREVIEW_PREVIOUS_FILE);
    match session {
        Some(session) if session.had_previous && previous.is_file() => {
            let bytes = fs::read(&previous).map_err(|e| io("reading previous preview", &e))?;
            if session.previous_hash.as_deref() != Some(sha256_hex(&bytes).as_str()) {
                return Err(ProjectError::new(
                    "PREVIEW_CONFLICT",
                    "previous preview snapshot changed since the session started; refusing to restore it",
                ));
            }
            atomic_write_bytes(&channel_dir.join(PREVIEW_FILE), &bytes)?;
        }
        _ => {
            let current = channel_dir.join(PREVIEW_FILE);
            if current.is_file() {
                fs::remove_file(&current).map_err(|e| io("removing preview", &e))?;
            }
        }
    }
    for name in [PREVIEW_PREVIOUS_FILE, PREVIEW_SESSION_FILE] {
        let path = channel_dir.join(name);
        if path.is_file() {
            let _ = fs::remove_file(path);
        }
    }
    Ok(live_preview_status(channel_dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> ThemeTokens {
        ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap()
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("scarlix-preview-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn publish_then_revert_removes_preview() {
        let dir = temp_dir("basic");
        let status = live_preview_publish(&dir, &tokens(), None, "Draft").unwrap();
        assert!(status.active);
        assert_eq!(status.revision, Some(1));
        let status = live_preview_publish(&dir, &tokens(), None, "Draft 2").unwrap();
        assert_eq!(status.revision, Some(2));
        let status = live_preview_revert(&dir).unwrap();
        assert!(!status.active);
        assert!(!status.session_active);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn revert_restores_previous_payload() {
        let dir = temp_dir("restore");
        // A preview was already active before the session.
        live_preview_publish(&dir, &tokens(), None, "Before").unwrap();
        live_preview_revert(&dir).unwrap();
        // Simulate a shell-owned previous payload by publishing and
        // ending the session manually: remove session bookkeeping.
        live_preview_publish(&dir, &tokens(), None, "Shell state").unwrap();
        let _ = fs::remove_file(dir.join(PREVIEW_SESSION_FILE));
        let _ = fs::remove_file(dir.join(PREVIEW_PREVIOUS_FILE));
        let before = fs::read(dir.join(PREVIEW_FILE)).unwrap();
        live_preview_publish(&dir, &tokens(), None, "Experiment").unwrap();
        live_preview_revert(&dir).unwrap();
        assert_eq!(fs::read(dir.join(PREVIEW_FILE)).unwrap(), before);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_tokens_never_published() {
        let dir = temp_dir("invalid");
        let mut bad = tokens();
        bad.colors.insert("primary".into(), "not-a-color".into());
        assert!(live_preview_publish(&dir, &bad, None, "Bad").is_err());
        assert!(!live_preview_status(&dir).active);
        let _ = fs::remove_dir_all(&dir);
    }
}
