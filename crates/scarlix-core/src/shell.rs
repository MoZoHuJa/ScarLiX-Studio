//! Shell switching (Milestone L1): runtime types, lockfile, readiness,
//! automatic rollback, dry-run, guard flag and shell-agnostic actions.
//!
//! Safety rules (ADR-007), enforced here and not left to the UI:
//!
//! - A running shell is **never** stopped without an explicit guard
//!   confirmation (`SwitchGuard::confirmed_stop_current`), which the UI
//!   may only set from a deliberate user action with confirmation.
//! - Processes are only ever addressed by the exact PID Studio itself
//!   started or recorded in its lockfile — never by name, never by
//!   pattern (`pkill`-style killing is refused by construction: there
//!   is no API for it).
//! - Dry-run is the default. Execution requires `dry_run: false` *and*
//!   the guard confirmation when a stop is involved.
//! - If the target shell fails its readiness probe, the switch rolls
//!   back automatically: the target (exact PID) is stopped and the
//!   previous shell is restarted and re-probed.
//! - Action bindings carry a `verified` flag with a source note.
//!   Unverified bindings are shown in plans but never executed.
//!
//! This module is target-independent (ADR-003): shells are described
//! by [`ShellDescriptor`] data supplied by adapters/host. Tests use a
//! mock [`ShellProcessControl`]; no test ever touches a real shell.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::storage::ProjectError;
use crate::validate::ValidationError;

/// How a shell process is hosted. Determines what start/stop can mean;
/// `Unknown` shells can be described and compared but never switched to
/// automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShellRuntimeKind {
    /// A single native binary Studio can spawn directly.
    NativeBinary,
    /// A Quickshell configuration (`qs -c <name>` / vendor CLI wrapper).
    QuickshellConfig,
    /// A systemd user service (start/stop via `systemctl --user`).
    SystemdUserService,
    /// Runtime not verified; switching is refused.
    Unknown,
}

/// How Studio may stop a shell it started. There is deliberately no
/// "kill by name" variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum StopStrategy {
    /// Send SIGTERM to the exact PID Studio started/recorded.
    SignalExactPid,
    /// Run a verified vendor IPC/CLI command (argv, no shell).
    IpcCommand { argv: Vec<String> },
    /// No verified stop path: Studio will not stop this shell.
    Unsupported { reason: String },
}

/// How Studio checks that a freshly started shell actually came up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ReadinessProbe {
    /// The exact spawned PID is still alive after the settle attempts.
    ProcessAlive,
    /// A verified vendor command exits successfully (argv, no shell).
    IpcCommand { argv: Vec<String> },
    /// No verified probe: readiness is `unknown`, which fails closed
    /// (the switch rolls back) unless the user accepts it in the guard.
    Unknown { reason: String },
}

/// Shell-agnostic user actions. Keybinds and UI buttons bind to these,
/// never to a vendor command directly, so they survive a shell change
/// (Milestone L3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShellAction {
    ToggleLauncher,
    ToggleControlCenter,
    ToggleNotifications,
    TogglePowerMenu,
    LockScreen,
    Screenshot,
    VolumeUp,
    VolumeDown,
    VolumeMute,
    BrightnessUp,
    BrightnessDown,
    MediaPlayPause,
    MediaNext,
    MediaPrevious,
}

impl ShellAction {
    pub fn id(self) -> &'static str {
        match self {
            ShellAction::ToggleLauncher => "toggle-launcher",
            ShellAction::ToggleControlCenter => "toggle-control-center",
            ShellAction::ToggleNotifications => "toggle-notifications",
            ShellAction::TogglePowerMenu => "toggle-power-menu",
            ShellAction::LockScreen => "lock-screen",
            ShellAction::Screenshot => "screenshot",
            ShellAction::VolumeUp => "volume-up",
            ShellAction::VolumeDown => "volume-down",
            ShellAction::VolumeMute => "volume-mute",
            ShellAction::BrightnessUp => "brightness-up",
            ShellAction::BrightnessDown => "brightness-down",
            ShellAction::MediaPlayPause => "media-play-pause",
            ShellAction::MediaNext => "media-next",
            ShellAction::MediaPrevious => "media-previous",
        }
    }

    pub fn from_id(id: &str) -> Option<ShellAction> {
        use ShellAction::*;
        Some(match id {
            "toggle-launcher" => ToggleLauncher,
            "toggle-control-center" => ToggleControlCenter,
            "toggle-notifications" => ToggleNotifications,
            "toggle-power-menu" => TogglePowerMenu,
            "lock-screen" => LockScreen,
            "screenshot" => Screenshot,
            "volume-up" => VolumeUp,
            "volume-down" => VolumeDown,
            "volume-mute" => VolumeMute,
            "brightness-up" => BrightnessUp,
            "brightness-down" => BrightnessDown,
            "media-play-pause" => MediaPlayPause,
            "media-next" => MediaNext,
            "media-previous" => MediaPrevious,
            _ => return None,
        })
    }

    pub fn all() -> &'static [ShellAction] {
        use ShellAction::*;
        &[
            ToggleLauncher,
            ToggleControlCenter,
            ToggleNotifications,
            TogglePowerMenu,
            LockScreen,
            Screenshot,
            VolumeUp,
            VolumeDown,
            VolumeMute,
            BrightnessUp,
            BrightnessDown,
            MediaPlayPause,
            MediaNext,
            MediaPrevious,
        ]
    }
}

/// One shell's binding for a shell-agnostic action. `argv: None` means
/// the shell has no (verified) equivalent; `verified: false` bindings
/// are display-only and are never executed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellActionBinding {
    pub action: ShellAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argv: Option<Vec<String>>,
    pub verified: bool,
    /// Where the binding was verified (official docs / installed
    /// binary help), or why it is unknown.
    pub source: String,
}

impl ShellActionBinding {
    pub fn verified(action: ShellAction, argv: &[&str], source: &str) -> Self {
        Self {
            action,
            argv: Some(argv.iter().map(|s| s.to_string()).collect()),
            verified: true,
            source: source.to_string(),
        }
    }

    pub fn unknown(action: ShellAction, reason: &str) -> Self {
        Self {
            action,
            argv: None,
            verified: false,
            source: reason.to_string(),
        }
    }

    /// Executable only when verified and an argv exists.
    pub fn executable_argv(&self) -> Option<&[String]> {
        if self.verified {
            self.argv.as_deref()
        } else {
            None
        }
    }
}

/// Everything Studio knows about one switchable shell. Pure data,
/// supplied by the adapter/host; the core never hard-codes a target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellDescriptor {
    pub id: String,
    pub name: String,
    pub adapter_id: String,
    pub runtime: ShellRuntimeKind,
    /// Verified start argv (no shell). Empty = not verified, switching
    /// to this shell is refused.
    pub start_argv: Vec<String>,
    pub stop: StopStrategy,
    pub readiness: ReadinessProbe,
    #[serde(default)]
    pub actions: Vec<ShellActionBinding>,
    /// Compositors this shell is verified/claimed for, e.g. `["niri"]`.
    #[serde(default)]
    pub compositors: Vec<String>,
    pub notes: String,
}

impl ShellDescriptor {
    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if self.id.is_empty()
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            errors.push(ValidationError::new(
                "shell.id",
                format!("invalid shell id {:?}", self.id),
            ));
        }
        if self.name.trim().is_empty() {
            errors.push(ValidationError::new("shell.name", "required"));
        }
        let mut seen = Vec::new();
        for binding in &self.actions {
            if seen.contains(&binding.action) {
                errors.push(ValidationError::new(
                    "shell.actions",
                    format!("duplicate binding for {}", binding.action.id()),
                ));
            }
            seen.push(binding.action);
            if binding.verified && binding.argv.as_ref().is_none_or(|a| a.is_empty()) {
                errors.push(ValidationError::new(
                    "shell.actions",
                    format!("verified binding {} has no argv", binding.action.id()),
                ));
            }
            if binding.source.trim().is_empty() {
                errors.push(ValidationError::new(
                    "shell.actions",
                    format!("binding {} has no source note", binding.action.id()),
                ));
            }
        }
        errors
    }

    pub fn binding(&self, action: ShellAction) -> Option<&ShellActionBinding> {
        self.actions.iter().find(|b| b.action == action)
    }

    /// Whether Studio may start this shell at all.
    pub fn switchable(&self) -> bool {
        self.runtime != ShellRuntimeKind::Unknown && !self.start_argv.is_empty()
    }
}

/// The guard flag: explicit user intent, collected in the UI with a
/// confirmation step. Defaults are the safe ones (dry-run, no stop).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchGuard {
    /// Plan only; execute nothing. Default `true`.
    pub dry_run: bool,
    /// The user explicitly confirmed stopping the currently running
    /// shell. Without this, execution refuses when a stop is needed.
    pub confirmed_stop_current: bool,
    /// The user accepts a target whose readiness cannot be probed
    /// (`ReadinessProbe::Unknown`). Default `false` (fail closed).
    pub accept_unknown_readiness: bool,
}

impl Default for SwitchGuard {
    fn default() -> Self {
        Self {
            dry_run: true,
            confirmed_stop_current: false,
            accept_unknown_readiness: false,
        }
    }
}

/// One planned step, shown to the user before anything runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchStep {
    /// `acquire-lock` | `stop-current` | `start-target` |
    /// `readiness` | `rollback-stop-target` | `rollback-restart-previous`
    /// | `release-lock`
    pub kind: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub argv: Vec<String>,
    /// True when this step needs the guard confirmation.
    pub requires_confirmation: bool,
}

/// Immutable switch plan (dry-run output). Execution re-checks the
/// guard; a plan alone never authorizes stopping anything.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchPlan {
    pub from_shell_id: Option<String>,
    pub to_shell_id: String,
    pub steps: Vec<SwitchStep>,
    pub warnings: Vec<String>,
    /// Reasons execution would be refused right now (empty = runnable
    /// once the guard confirms).
    pub blockers: Vec<String>,
}

/// Build the dry-run plan for switching `from` (may be `None` when no
/// shell is recorded as running) to `to`. Pure: touches nothing.
pub fn plan_switch(from: Option<&ShellDescriptor>, to: &ShellDescriptor) -> SwitchPlan {
    let mut steps = Vec::new();
    let mut warnings = Vec::new();
    let mut blockers = Vec::new();

    if let Some(from) = from {
        if from.id == to.id {
            blockers.push(format!("{} is already the recorded shell", to.name));
        }
    }
    if !to.switchable() {
        blockers.push(format!(
            "{} has no verified start command; Studio will not guess one",
            to.name
        ));
    }
    // Rollback must be able to stop the target before restarting
    // the previous shell, or two shells could end up running
    // (audit V8).
    if from.is_some() {
        if let StopStrategy::Unsupported { reason } = &to.stop {
            blockers.push(format!(
                "rollback could not stop {} ({reason}); refusing to switch away from a running shell",
                to.name
            ));
        }
    }
    if let ReadinessProbe::Unknown { reason } = &to.readiness {
        warnings.push(format!(
            "readiness of {} cannot be probed ({reason}); execution fails closed unless explicitly accepted",
            to.name
        ));
    }

    steps.push(SwitchStep {
        kind: "acquire-lock".into(),
        description: "Acquire the Studio shell-switch lockfile (one switch at a time)".into(),
        argv: Vec::new(),
        requires_confirmation: false,
    });
    if let Some(from) = from {
        match &from.stop {
            StopStrategy::SignalExactPid => steps.push(SwitchStep {
                kind: "stop-current".into(),
                description: format!(
                    "Stop {} by SIGTERM to its exact recorded PID (never by name)",
                    from.name
                ),
                argv: Vec::new(),
                requires_confirmation: true,
            }),
            StopStrategy::IpcCommand { argv } => steps.push(SwitchStep {
                kind: "stop-current".into(),
                description: format!("Stop {} via its verified IPC command", from.name),
                argv: argv.clone(),
                requires_confirmation: true,
            }),
            StopStrategy::Unsupported { reason } => {
                blockers.push(format!(
                    "no verified way to stop {} ({reason}); stop it yourself first, then switch",
                    from.name
                ));
            }
        }
    }
    steps.push(SwitchStep {
        kind: "start-target".into(),
        description: format!("Start {}", to.name),
        argv: to.start_argv.clone(),
        requires_confirmation: false,
    });
    steps.push(SwitchStep {
        kind: "readiness".into(),
        description: match &to.readiness {
            ReadinessProbe::ProcessAlive => {
                format!("Check the exact {} PID stays alive", to.name)
            }
            ReadinessProbe::IpcCommand { .. } => {
                format!("Probe {} readiness via its verified IPC command", to.name)
            }
            ReadinessProbe::Unknown { .. } => {
                format!("Readiness of {} is unknown (fail closed)", to.name)
            }
        },
        argv: match &to.readiness {
            ReadinessProbe::IpcCommand { argv } => argv.clone(),
            _ => Vec::new(),
        },
        requires_confirmation: false,
    });
    if let Some(from) = from {
        steps.push(SwitchStep {
            kind: "rollback-stop-target".into(),
            description: format!(
                "On readiness failure: stop {} (exact PID) automatically",
                to.name
            ),
            argv: Vec::new(),
            requires_confirmation: false,
        });
        steps.push(SwitchStep {
            kind: "rollback-restart-previous".into(),
            description: format!(
                "On readiness failure: restart {} and re-probe it",
                from.name
            ),
            argv: from.start_argv.clone(),
            requires_confirmation: false,
        });
        if from.start_argv.is_empty() {
            warnings.push(format!(
                "{} has no verified start command, so rollback cannot restart it automatically",
                from.name
            ));
        }
    }
    steps.push(SwitchStep {
        kind: "release-lock".into(),
        description: "Record the running shell + exact PID in the lockfile state".into(),
        argv: Vec::new(),
        requires_confirmation: false,
    });

    SwitchPlan {
        from_shell_id: from.map(|f| f.id.clone()),
        to_shell_id: to.id.clone(),
        steps,
        warnings,
        blockers,
    }
}

/// Lockfile state: which shell Studio last started, and its exact PID.
/// This is the only PID Studio will ever signal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellLockState {
    pub shell_id: String,
    pub pid: u32,
    /// Process start time (`/proc/<pid>/stat` field 22) and
    /// executable recorded when Studio started the shell. Before
    /// signalling, both must still match — a recycled PID belonging
    /// to another process is never signalled (audit K1). Legacy
    /// state without identity is treated as unverified.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_start_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable: Option<String>,
    /// Opaque token of the switch that wrote this state; release only
    /// ever removes state carrying our own token.
    pub token: String,
}

/// (start-time, executable) identity of a live process from /proc.
/// `None` for pid <= 1, dead processes and zombies.
pub fn process_identity(pid: u32) -> Option<(String, String)> {
    if pid <= 1 {
        return None;
    }
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // comm may contain spaces/parens: fields after the last ')'.
    let after = stat.rsplit_once(')')?.1;
    let fields: Vec<&str> = after.split_whitespace().collect();
    // fields[0] is state (field 3 overall); starttime is field 22,
    // i.e. fields[19] here.
    if fields.first().map(|s| *s == "Z").unwrap_or(true) {
        return None;
    }
    let start_time = fields.get(19)?.to_string();
    let executable = std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()?
        .display()
        .to_string();
    Some((start_time, executable))
}

/// True only when the recorded state still describes the same live
/// process (identity recorded and matching).
pub fn recorded_process_matches(state: &ShellLockState) -> bool {
    if state.pid <= 1 {
        return false;
    }
    match (
        &state.process_start_time,
        &state.executable,
        process_identity(state.pid),
    ) {
        (Some(start), Some(exe), Some((current_start, current_exe))) => {
            *start == current_start && *exe == current_exe
        }
        _ => false,
    }
}

pub const SHELL_LOCK_FILE: &str = "shell-switch.lock.json";
pub const SHELL_STATE_FILE: &str = "shell-running.json";

fn write_json_atomic(path: &Path, text: &str) -> Result<(), ProjectError> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)
        .map_err(|e| ProjectError::new("SHELL_IO", format!("writing {}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, path)
        .map_err(|e| ProjectError::new("SHELL_IO", format!("renaming {}: {e}", path.display())))
}

/// Acquire the switch lock. Fails when another switch holds it and its
/// recorded PID is alive (per `is_alive`); a stale lock (dead PID) is
/// replaced and reported via the returned flag.
pub fn acquire_switch_lock(
    state_dir: &Path,
    token: &str,
    owner_pid: u32,
    is_alive: &dyn Fn(u32) -> bool,
) -> Result<bool, ProjectError> {
    std::fs::create_dir_all(state_dir).map_err(|e| {
        ProjectError::new("SHELL_IO", format!("creating {}: {e}", state_dir.display()))
    })?;
    let lock_path = state_dir.join(SHELL_LOCK_FILE);
    let state = ShellLockState {
        shell_id: String::new(),
        pid: owner_pid,
        process_start_time: None,
        executable: None,
        token: token.to_string(),
    };
    let text = serde_json::to_string_pretty(&state).expect("lock state serializes");
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)
    {
        Ok(mut file) => {
            file.write_all(text.as_bytes())
                .map_err(|e| ProjectError::new("SHELL_IO", format!("writing lock: {e}")))?;
            Ok(false)
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let existing = read_lock_state(&lock_path);
            match existing {
                Some(prev) if prev.pid > 1 && is_alive(prev.pid) => Err(ProjectError::new(
                    "SHELL_LOCK_HELD",
                    format!(
                        "another shell switch is in progress (pid {}); refusing to run two switches at once",
                        prev.pid
                    ),
                )),
                _ => {
                    // Stale/unreadable lock: move it aside atomically
                    // (only one racer wins the rename), then create
                    // ours with create_new so two concurrent stale
                    // replacements cannot both succeed (audit V8).
                    let trash = state_dir.join(format!(
                        "{SHELL_LOCK_FILE}.stale-{}-{}",
                        std::process::id(),
                        token.chars().filter(|c| c.is_ascii_alphanumeric()).take(16).collect::<String>()
                    ));
                    if std::fs::rename(&lock_path, &trash).is_err() {
                        return Err(ProjectError::new(
                            "SHELL_LOCK_HELD",
                            "another shell switch replaced the stale lock first; refusing to run two switches at once",
                        ));
                    }
                    let _ = std::fs::remove_file(&trash);
                    match OpenOptions::new().write(true).create_new(true).open(&lock_path) {
                        Ok(mut file) => {
                            file.write_all(text.as_bytes()).map_err(|e| {
                                ProjectError::new("SHELL_IO", format!("writing lock: {e}"))
                            })?;
                            Ok(true)
                        }
                        Err(_) => Err(ProjectError::new(
                            "SHELL_LOCK_HELD",
                            "another shell switch acquired the lock first; refusing to run two switches at once",
                        )),
                    }
                }
            }
        }
        Err(e) => Err(ProjectError::new(
            "SHELL_IO",
            format!("creating lock {}: {e}", lock_path.display()),
        )),
    }
}

pub fn read_lock_state(path: &Path) -> Option<ShellLockState> {
    let text = crate::storage::read_string_bounded(path, 64 * 1024).ok()?;
    serde_json::from_str(&text).ok()
}

/// Release the switch lock, but only if it still carries our token.
pub fn release_switch_lock(state_dir: &Path, token: &str) {
    let lock_path = state_dir.join(SHELL_LOCK_FILE);
    if let Some(state) = read_lock_state(&lock_path) {
        if state.token == token {
            let _ = std::fs::remove_file(&lock_path);
        }
    }
}

/// Record / read which shell Studio last started (exact PID).
pub fn record_running_shell(
    state_dir: &Path,
    shell_id: &str,
    pid: u32,
    token: &str,
) -> Result<(), ProjectError> {
    std::fs::create_dir_all(state_dir).map_err(|e| {
        ProjectError::new("SHELL_IO", format!("creating {}: {e}", state_dir.display()))
    })?;
    if pid <= 1 {
        return Err(ProjectError::new(
            "SHELL_PID_INVALID",
            format!("refusing to record pid {pid} as a running shell"),
        ));
    }
    let identity = process_identity(pid);
    let state = ShellLockState {
        shell_id: shell_id.to_string(),
        pid,
        process_start_time: identity.as_ref().map(|(start, _)| start.clone()),
        executable: identity.map(|(_, exe)| exe),
        token: token.to_string(),
    };
    let text = serde_json::to_string_pretty(&state).expect("state serializes");
    write_json_atomic(&state_dir.join(SHELL_STATE_FILE), &text)
}

pub fn read_running_shell(state_dir: &Path) -> Option<ShellLockState> {
    read_lock_state(&state_dir.join(SHELL_STATE_FILE))
}

/// Process operations the switch executor needs. The real
/// implementation spawns argv directly (no shell) and signals exact
/// PIDs only; tests inject a mock so no real shell is ever touched.
pub trait ShellProcessControl {
    /// Spawn argv detached; return the exact PID.
    fn spawn(&mut self, argv: &[String]) -> Result<u32, ProjectError>;
    fn is_alive(&mut self, pid: u32) -> bool;
    /// SIGTERM to this exact PID only.
    fn terminate_exact(&mut self, pid: u32) -> Result<(), ProjectError>;
    /// Run a verified probe/IPC argv; Ok(true) = success exit.
    fn run_probe(&mut self, argv: &[String]) -> Result<bool, ProjectError>;
}

/// Real process control. `spawn` never uses a shell; `terminate_exact`
/// signals one PID via `kill -TERM <pid>` (no name/pattern matching
/// exists in this API).
pub struct SystemProcessControl {
    children: std::collections::BTreeMap<u32, std::process::Child>,
}

impl Default for SystemProcessControl {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemProcessControl {
    pub fn new() -> Self {
        Self {
            children: Default::default(),
        }
    }
}

impl ShellProcessControl for SystemProcessControl {
    fn spawn(&mut self, argv: &[String]) -> Result<u32, ProjectError> {
        let (program, args) = argv
            .split_first()
            .ok_or_else(|| ProjectError::new("SHELL_NO_COMMAND", "empty start command"))?;
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| ProjectError::new("SHELL_SPAWN", format!("starting {program}: {e}")))?;
        let pid = child.id();
        // Keep the Child handle so exited shells are reaped instead
        // of lingering as zombies that look alive (audit V8).
        self.children.insert(pid, child);
        Ok(pid)
    }

    fn is_alive(&mut self, pid: u32) -> bool {
        if pid <= 1 {
            return false;
        }
        if let Some(child) = self.children.get_mut(&pid) {
            match child.try_wait() {
                Ok(Some(_)) => {
                    self.children.remove(&pid);
                    return false;
                }
                Ok(None) => return process_identity(pid).is_some(),
                Err(_) => return false,
            }
        }
        process_identity(pid).is_some()
    }

    fn terminate_exact(&mut self, pid: u32) -> Result<(), ProjectError> {
        if pid <= 1 {
            return Err(ProjectError::new(
                "SHELL_PID_INVALID",
                format!("refusing to signal pid {pid}"),
            ));
        }
        if !self.is_alive(pid) {
            return Ok(());
        }
        let status = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()
            .map_err(|e| ProjectError::new("SHELL_STOP", format!("kill -TERM {pid}: {e}")))?;
        if status.success() || !self.is_alive(pid) {
            Ok(())
        } else {
            Err(ProjectError::new(
                "SHELL_STOP",
                format!("SIGTERM to exact pid {pid} failed"),
            ))
        }
    }

    fn run_probe(&mut self, argv: &[String]) -> Result<bool, ProjectError> {
        let (program, args) = argv
            .split_first()
            .ok_or_else(|| ProjectError::new("SHELL_NO_COMMAND", "empty probe command"))?;
        let mut command = Command::new(program);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            command.process_group(0);
        }
        let mut child = command
            .spawn()
            .map_err(|e| ProjectError::new("SHELL_PROBE", format!("{program}: {e}")))?;
        // Bounded probe (audit V8): a hanging IPC command must not
        // hold the switch lock forever.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return Ok(status.success()),
                Ok(None) => {
                    if std::time::Instant::now() > deadline {
                        #[cfg(unix)]
                        {
                            let _ = Command::new("kill")
                                .args(["-TERM", &format!("-{}", child.id())])
                                .status();
                        }
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(ProjectError::new(
                            "SHELL_PROBE_TIMEOUT",
                            format!("probe {program} exceeded 5s and was stopped"),
                        ));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                Err(e) => return Err(ProjectError::new("SHELL_PROBE", format!("{program}: {e}"))),
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SwitchOutcome {
    /// Guard said dry-run; nothing was executed.
    DryRun,
    /// Target started and passed readiness.
    Switched,
    /// Target is running but recording it failed: Studio does not
    /// know its exact PID durably, so it must not claim a clean
    /// switch (audit V8).
    SwitchedUnrecorded,
    /// Target failed readiness; previous shell was restarted.
    RolledBack,
    /// Target failed readiness and there was no previous shell to
    /// restart (or its restart also failed — see report notes).
    FailedNoRollback,
    /// Refused before touching anything (guard/blockers/lock).
    Refused,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchReport {
    pub outcome: SwitchOutcome,
    pub plan: SwitchPlan,
    /// Steps actually executed, in order (kind strings).
    pub executed: Vec<String>,
    pub notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running_shell_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running_pid: Option<u32>,
}

/// Readiness check with bounded attempts. `settle` is called between
/// attempts (the host sleeps; tests pass a no-op).
fn probe_readiness(
    control: &mut dyn ShellProcessControl,
    descriptor: &ShellDescriptor,
    pid: u32,
    attempts: u32,
    accept_unknown: bool,
    settle: &mut dyn FnMut(),
) -> bool {
    match &descriptor.readiness {
        ReadinessProbe::Unknown { .. } => accept_unknown && control.is_alive(pid),
        ReadinessProbe::ProcessAlive => {
            for attempt in 0..attempts.max(1) {
                if attempt > 0 {
                    settle();
                }
                if !control.is_alive(pid) {
                    return false;
                }
            }
            true
        }
        ReadinessProbe::IpcCommand { argv } => {
            for attempt in 0..attempts.max(1) {
                if attempt > 0 {
                    settle();
                }
                if !control.is_alive(pid) {
                    return false;
                }
                if matches!(control.run_probe(argv), Ok(true)) {
                    return true;
                }
            }
            false
        }
    }
}

fn stop_shell(
    control: &mut dyn ShellProcessControl,
    descriptor: &ShellDescriptor,
    pid: u32,
) -> Result<(), ProjectError> {
    match &descriptor.stop {
        StopStrategy::SignalExactPid => control.terminate_exact(pid),
        StopStrategy::IpcCommand { argv } => match control.run_probe(argv) {
            Ok(true) => Ok(()),
            Ok(false) => Err(ProjectError::new(
                "SHELL_STOP",
                format!("stop command for {} exited non-zero", descriptor.name),
            )),
            Err(e) => Err(e),
        },
        StopStrategy::Unsupported { reason } => Err(ProjectError::new(
            "SHELL_STOP_UNSUPPORTED",
            format!("cannot stop {}: {reason}", descriptor.name),
        )),
    }
}

/// Execute a switch under the guard. `current` is the recorded running
/// shell (descriptor + exact PID) when Studio started one; a shell
/// Studio did not start is never signalled — the plan then has no
/// stop step and the user stops it themselves.
///
/// Rollback: if the target fails readiness it is stopped (exact PID)
/// and the previous shell is restarted and re-probed automatically.
#[allow(clippy::too_many_arguments)]
pub fn execute_switch(
    current: Option<(&ShellDescriptor, u32)>,
    to: &ShellDescriptor,
    guard: SwitchGuard,
    state_dir: &Path,
    token: &str,
    readiness_attempts: u32,
    control: &mut dyn ShellProcessControl,
    settle: &mut dyn FnMut(),
) -> SwitchReport {
    let plan = plan_switch(current.map(|(d, _)| d), to);
    let mut report = SwitchReport {
        outcome: SwitchOutcome::Refused,
        plan,
        executed: Vec::new(),
        notes: Vec::new(),
        running_shell_id: current.map(|(d, _)| d.id.clone()),
        running_pid: current.map(|(_, pid)| pid),
    };

    if guard.dry_run {
        report.outcome = SwitchOutcome::DryRun;
        report
            .notes
            .push("dry-run: nothing was started or stopped".into());
        return report;
    }
    if !report.plan.blockers.is_empty() {
        report.notes.extend(report.plan.blockers.clone());
        return report;
    }
    if current.is_some() && !guard.confirmed_stop_current {
        report.notes.push(
            "refused: stopping the running shell needs explicit confirmation in the UI".into(),
        );
        return report;
    }
    if let Some((_, pid)) = current {
        if pid <= 1 {
            report.notes.push(format!(
                "refused: recorded shell pid {pid} is not a signalable process"
            ));
            return report;
        }
    }
    if matches!(to.readiness, ReadinessProbe::Unknown { .. }) && !guard.accept_unknown_readiness {
        report
            .notes
            .push("refused: target readiness is unknown and was not explicitly accepted".into());
        return report;
    }

    // Lock: one switch at a time; stale locks are replaced + noted.
    let owner_pid = std::process::id();
    match acquire_switch_lock(state_dir, token, owner_pid, &|pid| {
        // Liveness for the lock holder only; never signals anything.
        pid == owner_pid || process_identity(pid).is_some()
    }) {
        Ok(true) => report.notes.push("replaced a stale switch lock".into()),
        Ok(false) => {}
        Err(e) => {
            report.notes.push(e.message);
            return report;
        }
    }
    report.executed.push("acquire-lock".into());

    let finish = |_report: &mut SwitchReport| {
        release_switch_lock(state_dir, token);
    };

    // Stop current (only the exact recorded PID, only when confirmed).
    if let Some((from, pid)) = current {
        if let Err(e) = stop_shell(control, from, pid) {
            report
                .notes
                .push(format!("stopping {} failed: {}", from.name, e.message));
            finish(&mut report);
            return report;
        }
        // Wait for the old shell to actually exit before starting
        // the target (audit V8).
        let mut exited = !control.is_alive(pid);
        for _ in 0..readiness_attempts.max(1) {
            if exited {
                break;
            }
            settle();
            exited = !control.is_alive(pid);
        }
        if !exited {
            report.notes.push(format!(
                "{} (exact pid {pid}) did not exit after stop; refusing to start {} alongside it",
                from.name, to.name
            ));
            report.running_shell_id = Some(from.id.clone());
            report.running_pid = Some(pid);
            finish(&mut report);
            return report;
        }
        report.executed.push("stop-current".into());
        report.running_shell_id = None;
        report.running_pid = None;
    }

    // Start target + readiness.
    let target_pid = match control.spawn(&to.start_argv) {
        Ok(pid) => pid,
        Err(e) => {
            report
                .notes
                .push(format!("starting {} failed: {}", to.name, e.message));
            rollback(
                current,
                None,
                to,
                state_dir,
                token,
                readiness_attempts,
                guard.accept_unknown_readiness,
                control,
                settle,
                &mut report,
            );
            finish(&mut report);
            return report;
        }
    };
    report.executed.push("start-target".into());

    if probe_readiness(
        control,
        to,
        target_pid,
        readiness_attempts,
        guard.accept_unknown_readiness,
        settle,
    ) {
        report.executed.push("readiness".into());
        report.outcome = SwitchOutcome::Switched;
        report.running_shell_id = Some(to.id.clone());
        report.running_pid = Some(target_pid);
        if let Err(e) = record_running_shell(state_dir, &to.id, target_pid, token) {
            report.outcome = SwitchOutcome::SwitchedUnrecorded;
            report.notes.push(format!(
                "recording running shell failed: {}; {} is running (exact pid {target_pid}) but Studio has no durable record of it",
                e.message, to.name
            ));
        }
        finish(&mut report);
        return report;
    }

    report.notes.push(format!(
        "{} failed its readiness check; rolling back automatically",
        to.name
    ));
    rollback(
        current,
        Some(target_pid),
        to,
        state_dir,
        token,
        readiness_attempts,
        guard.accept_unknown_readiness,
        control,
        settle,
        &mut report,
    );
    finish(&mut report);
    report
}

#[allow(clippy::too_many_arguments)]
fn rollback(
    current: Option<(&ShellDescriptor, u32)>,
    target_pid: Option<u32>,
    to: &ShellDescriptor,
    state_dir: &Path,
    token: &str,
    readiness_attempts: u32,
    accept_unknown_readiness: bool,
    control: &mut dyn ShellProcessControl,
    settle: &mut dyn FnMut(),
    report: &mut SwitchReport,
) {
    if let Some(pid) = target_pid {
        match stop_shell(control, to, pid) {
            Ok(()) => {
                // Wait for exit before restarting the previous shell.
                let mut exited = !control.is_alive(pid);
                for _ in 0..readiness_attempts.max(1) {
                    if exited {
                        break;
                    }
                    settle();
                    exited = !control.is_alive(pid);
                }
                if !exited {
                    report.outcome = SwitchOutcome::FailedNoRollback;
                    report.running_shell_id = Some(to.id.clone());
                    report.running_pid = Some(pid);
                    report.notes.push(format!(
                        "rollback stopped {} (exact pid {pid}) but it did not exit; previous shell was not restarted alongside it",
                        to.name
                    ));
                    return;
                }
                report.executed.push("rollback-stop-target".into());
            }
            Err(e) => {
                // Do not restart the previous shell while the target
                // may still be running (audit V8).
                report.outcome = SwitchOutcome::FailedNoRollback;
                report.running_shell_id = Some(to.id.clone());
                report.running_pid = Some(pid);
                report.notes.push(format!(
                    "rollback could not stop {} (exact pid {pid}): {}; previous shell was not restarted alongside it",
                    to.name, e.message
                ));
                return;
            }
        }
    }
    match current {
        Some((from, _)) if !from.start_argv.is_empty() => match control.spawn(&from.start_argv) {
            Ok(pid) => {
                report.executed.push("rollback-restart-previous".into());
                if probe_readiness(
                    control,
                    from,
                    pid,
                    readiness_attempts,
                    accept_unknown_readiness,
                    settle,
                ) {
                    report.outcome = SwitchOutcome::RolledBack;
                    report.running_shell_id = Some(from.id.clone());
                    report.running_pid = Some(pid);
                    if let Err(e) = record_running_shell(state_dir, &from.id, pid, token) {
                        report
                            .notes
                            .push(format!("recording rolled-back shell failed: {}", e.message));
                    }
                } else {
                    report.outcome = SwitchOutcome::FailedNoRollback;
                    report.notes.push(format!(
                        "rollback restarted {} but it also failed readiness (exact pid {pid})",
                        from.name
                    ));
                    report.running_shell_id = Some(from.id.clone());
                    report.running_pid = Some(pid);
                }
            }
            Err(e) => {
                report.outcome = SwitchOutcome::FailedNoRollback;
                report.notes.push(format!(
                    "rollback could not restart {}: {}",
                    from.name, e.message
                ));
            }
        },
        _ => {
            report.outcome = SwitchOutcome::FailedNoRollback;
            report.running_shell_id = None;
            report.running_pid = None;
        }
    }
}

/// Resolve a shell-agnostic action to the argv that would run, or the
/// honest reason it cannot. Never executes anything.
pub fn plan_shell_action(
    descriptor: &ShellDescriptor,
    action: ShellAction,
) -> Result<Vec<String>, ProjectError> {
    match descriptor.binding(action) {
        Some(binding) => match binding.executable_argv() {
            Some(argv) => Ok(argv.to_vec()),
            None => Err(ProjectError::new(
                "SHELL_ACTION_UNVERIFIED",
                format!(
                    "{} on {} is not verified ({}); Studio will not run a guessed command",
                    action.id(),
                    descriptor.name,
                    binding.source
                ),
            )),
        },
        None => Err(ProjectError::new(
            "SHELL_ACTION_UNSUPPORTED",
            format!("{} declares no {} binding", descriptor.name, action.id()),
        )),
    }
}

/// State directory helper for the host: `<state_dir>` is chosen by the
/// caller (Tauri app data dir); the core never guesses a home path.
pub fn shell_state_dir(base: &Path) -> PathBuf {
    base.join("shell-switching")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn descriptor(id: &str) -> ShellDescriptor {
        ShellDescriptor {
            id: id.into(),
            name: id.into(),
            adapter_id: format!("scarlix.{id}"),
            runtime: ShellRuntimeKind::NativeBinary,
            start_argv: vec![id.into(), "-d".into()],
            stop: StopStrategy::SignalExactPid,
            readiness: ReadinessProbe::ProcessAlive,
            actions: vec![
                ShellActionBinding::verified(
                    ShellAction::ToggleLauncher,
                    &[id, "ipc", "launcher"],
                    "official docs (fixture)",
                ),
                ShellActionBinding::unknown(ShellAction::LockScreen, "no verified lock command"),
            ],
            compositors: vec!["niri".into()],
            notes: String::new(),
        }
    }

    /// Mock process control: fixture PIDs only, no real processes.
    struct Mock {
        alive: HashSet<u32>,
        next_pid: u32,
        spawned: Vec<Vec<String>>,
        terminated: Vec<u32>,
        /// Programs whose spawned PID dies immediately (readiness fail).
        dies_on_spawn: HashSet<String>,
        probe_ok: bool,
    }

    impl Mock {
        fn new() -> Self {
            Self {
                alive: HashSet::new(),
                next_pid: 1000,
                spawned: Vec::new(),
                terminated: Vec::new(),
                dies_on_spawn: HashSet::new(),
                probe_ok: true,
            }
        }
    }

    impl ShellProcessControl for Mock {
        fn spawn(&mut self, argv: &[String]) -> Result<u32, ProjectError> {
            self.spawned.push(argv.to_vec());
            let pid = self.next_pid;
            self.next_pid += 1;
            if !self.dies_on_spawn.contains(&argv[0]) {
                self.alive.insert(pid);
            }
            Ok(pid)
        }
        fn is_alive(&mut self, pid: u32) -> bool {
            self.alive.contains(&pid)
        }
        fn terminate_exact(&mut self, pid: u32) -> Result<(), ProjectError> {
            self.terminated.push(pid);
            self.alive.remove(&pid);
            Ok(())
        }
        fn run_probe(&mut self, _argv: &[String]) -> Result<bool, ProjectError> {
            Ok(self.probe_ok)
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("scarlix-shell-test-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn confirmed() -> SwitchGuard {
        SwitchGuard {
            dry_run: false,
            confirmed_stop_current: true,
            accept_unknown_readiness: false,
        }
    }

    #[test]
    fn dry_run_is_default_and_executes_nothing() {
        let from = descriptor("alpha");
        let to = descriptor("beta");
        let mut mock = Mock::new();
        mock.alive.insert(42);
        let dir = temp_dir("dry");
        let report = execute_switch(
            Some((&from, 42)),
            &to,
            SwitchGuard::default(),
            &dir,
            "tok",
            3,
            &mut mock,
            &mut || {},
        );
        assert_eq!(report.outcome, SwitchOutcome::DryRun);
        assert!(mock.spawned.is_empty() && mock.terminated.is_empty());
        assert!(report
            .plan
            .steps
            .iter()
            .any(|s| s.kind == "stop-current" && s.requires_confirmation));
    }

    #[test]
    fn refuses_to_stop_running_shell_without_confirmation() {
        let from = descriptor("alpha");
        let to = descriptor("beta");
        let mut mock = Mock::new();
        mock.alive.insert(42);
        let dir = temp_dir("guard");
        let guard = SwitchGuard {
            dry_run: false,
            confirmed_stop_current: false,
            accept_unknown_readiness: false,
        };
        let report = execute_switch(
            Some((&from, 42)),
            &to,
            guard,
            &dir,
            "tok",
            3,
            &mut mock,
            &mut || {},
        );
        assert_eq!(report.outcome, SwitchOutcome::Refused);
        assert!(mock.terminated.is_empty() && mock.spawned.is_empty());
        assert!(mock.alive.contains(&42));
    }

    #[test]
    fn successful_switch_stops_exact_pid_and_records_state() {
        let from = descriptor("alpha");
        let to = descriptor("beta");
        let mut mock = Mock::new();
        mock.alive.insert(42);
        let dir = temp_dir("ok");
        let report = execute_switch(
            Some((&from, 42)),
            &to,
            confirmed(),
            &dir,
            "tok",
            3,
            &mut mock,
            &mut || {},
        );
        assert_eq!(report.outcome, SwitchOutcome::Switched);
        assert_eq!(mock.terminated, vec![42]);
        let state = read_running_shell(&dir).unwrap();
        assert_eq!(state.shell_id, "beta");
        assert_eq!(Some(state.pid), report.running_pid);
        // Lock released after the switch.
        assert!(!dir.join(SHELL_LOCK_FILE).exists());
    }

    #[test]
    fn readiness_failure_rolls_back_to_previous_shell() {
        let from = descriptor("alpha");
        let to = descriptor("beta");
        let mut mock = Mock::new();
        mock.alive.insert(42);
        mock.dies_on_spawn.insert("beta".into());
        let dir = temp_dir("rollback");
        let report = execute_switch(
            Some((&from, 42)),
            &to,
            confirmed(),
            &dir,
            "tok",
            2,
            &mut mock,
            &mut || {},
        );
        assert_eq!(report.outcome, SwitchOutcome::RolledBack);
        assert_eq!(report.running_shell_id.as_deref(), Some("alpha"));
        assert!(report
            .executed
            .contains(&"rollback-restart-previous".to_string()));
        // Target exact PID was terminated during rollback.
        assert_eq!(mock.terminated.len(), 2);
        assert_eq!(read_running_shell(&dir).unwrap().shell_id, "alpha");
    }

    #[test]
    fn unknown_readiness_fails_closed_unless_accepted() {
        let mut to = descriptor("beta");
        to.readiness = ReadinessProbe::Unknown {
            reason: "no probe".into(),
        };
        let mut mock = Mock::new();
        let dir = temp_dir("unknown");
        let report = execute_switch(
            None,
            &to,
            confirmed(),
            &dir,
            "tok",
            2,
            &mut mock,
            &mut || {},
        );
        assert_eq!(report.outcome, SwitchOutcome::Refused);
        assert!(mock.spawned.is_empty());

        let guard = SwitchGuard {
            accept_unknown_readiness: true,
            ..confirmed()
        };
        let report = execute_switch(None, &to, guard, &dir, "tok", 2, &mut mock, &mut || {});
        assert_eq!(report.outcome, SwitchOutcome::Switched);
    }

    #[test]
    fn unverified_start_command_and_same_shell_are_blockers() {
        let mut to = descriptor("beta");
        to.start_argv.clear();
        let plan = plan_switch(None, &to);
        assert!(!plan.blockers.is_empty());
        let same = descriptor("alpha");
        let plan = plan_switch(Some(&same), &same);
        assert!(plan.blockers.iter().any(|b| b.contains("already")));
    }

    #[test]
    fn lockfile_blocks_concurrent_and_replaces_stale() {
        let dir = temp_dir("lock");
        let alive = |pid: u32| pid == 777;
        acquire_switch_lock(&dir, "a", 777, &alive).unwrap();
        let err = acquire_switch_lock(&dir, "b", 888, &alive).unwrap_err();
        assert_eq!(err.code, "SHELL_LOCK_HELD");
        // Holder died -> stale lock replaced and reported.
        let replaced = acquire_switch_lock(&dir, "b", 888, &|_| false).unwrap();
        assert!(replaced);
        // Release only removes our own token.
        release_switch_lock(&dir, "a");
        assert!(dir.join(SHELL_LOCK_FILE).exists());
        release_switch_lock(&dir, "b");
        assert!(!dir.join(SHELL_LOCK_FILE).exists());
    }

    #[test]
    fn actions_resolve_only_when_verified() {
        let shell = descriptor("alpha");
        assert_eq!(
            plan_shell_action(&shell, ShellAction::ToggleLauncher).unwrap(),
            vec!["alpha", "ipc", "launcher"]
        );
        let err = plan_shell_action(&shell, ShellAction::LockScreen).unwrap_err();
        assert_eq!(err.code, "SHELL_ACTION_UNVERIFIED");
        let err = plan_shell_action(&shell, ShellAction::Screenshot).unwrap_err();
        assert_eq!(err.code, "SHELL_ACTION_UNSUPPORTED");
        assert_eq!(
            ShellAction::from_id("toggle-launcher"),
            Some(ShellAction::ToggleLauncher)
        );
        assert_eq!(ShellAction::from_id("rm-rf"), None);
    }

    #[test]
    fn pid_zero_and_one_are_never_signalled() {
        let mut control = SystemProcessControl::new();
        assert!(!control.is_alive(0));
        assert!(!control.is_alive(1));
        assert_eq!(
            control.terminate_exact(0).unwrap_err().code,
            "SHELL_PID_INVALID"
        );
        assert_eq!(
            control.terminate_exact(1).unwrap_err().code,
            "SHELL_PID_INVALID"
        );
        // Identity: our own process matches; a fabricated start time
        // (PID reuse) does not.
        let own = std::process::id();
        let (start, exe) = process_identity(own).unwrap();
        let state = ShellLockState {
            shell_id: "x".into(),
            pid: own,
            process_start_time: Some(start),
            executable: Some(exe),
            token: "t".into(),
        };
        assert!(recorded_process_matches(&state));
        let mut reused = state.clone();
        reused.process_start_time = Some("1".into());
        assert!(!recorded_process_matches(&reused));
        let mut legacy = state;
        legacy.process_start_time = None;
        legacy.executable = None;
        assert!(!recorded_process_matches(&legacy));
    }

    #[test]
    fn descriptor_validation_catches_duplicates_and_sourceless() {
        let mut shell = descriptor("alpha");
        assert!(shell.validate().is_empty());
        shell.actions.push(ShellActionBinding::verified(
            ShellAction::ToggleLauncher,
            &["x"],
            "",
        ));
        assert_eq!(shell.validate().len(), 2);
    }
}
