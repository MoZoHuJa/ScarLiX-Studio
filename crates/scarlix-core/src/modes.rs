//! Desktop modes (Milestone M1): Gaming / Focus / Presentation.
//!
//! A mode is a declarative profile of *intent*: compositor effects
//! (animations, gaps), notification policy, shell visibility and an
//! explicit list of process actions. Safety rules, enforced here and
//! not left to the UI (same posture as ADR-007 shell switching):
//!
//! - **Freeze vs stop is explicit.** `Freeze` (SIGSTOP) pauses a
//!   process and is always reversible by thawing (SIGCONT); nothing
//!   is lost. `Stop` (SIGTERM) ends it; unsaved state may be lost and
//!   Studio cannot restart what it did not start. The two are never
//!   conflated and every plan spells out which one applies.
//! - **Nothing is killed by default.** Built-in modes carry no process
//!   actions at all. A process action exists only when the user added
//!   it with an exact PID, and `Stop` additionally needs a per-action
//!   explicit confirmation flag. Processes are addressed by exact PID
//!   only — there is no by-name API.
//! - **Dry-run by default.** Execution requires `dry_run: false` and
//!   the guard confirmations the plan asks for.
//! - **Clean teardown.** Leaving a mode reverses exactly what entering
//!   did, in reverse order: thaw frozen PIDs, clear the overlay
//!   (empty overlay file, so the compositor live-reloads back), and
//!   clear the recorded state. Teardown continues past individual
//!   failures and reports them; it never stops at the first error.
//! - **Overlay-config technique.** Compositor effects are expressed
//!   as an overlay file the compositor includes (for niri this is
//!   verified: `include optional=true`, live-reload; see
//!   `docs/adapters/niri-verification.md`). The core stays
//!   target-independent (ADR-003): it produces the *intent* and an
//!   adapter renders the overlay text. Studio only ever writes its
//!   own overlay file through the transactional pipeline (ADR-006);
//!   the user's main config is never edited — adding the one
//!   `include` line is a manual, documented step.
//! - Notification suppression and shell visibility are intent with an
//!   honest binding status: until a vendor binding is verified from
//!   official sources they are reported `unknown` and never executed.
//!
//! Tests use a mock [`ModeProcessControl`]; no test signals a real
//! process.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::storage::ProjectError;
use crate::validate::ValidationError;

/// The three built-in mode kinds plus user-defined profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModeKind {
    Gaming,
    Focus,
    Presentation,
    Custom,
}

impl ModeKind {
    pub fn id(self) -> &'static str {
        match self {
            ModeKind::Gaming => "gaming",
            ModeKind::Focus => "focus",
            ModeKind::Presentation => "presentation",
            ModeKind::Custom => "custom",
        }
    }
}

/// What a mode wants notifications to do. Binding to a real shell is
/// adapter territory; unverified bindings stay `unknown`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotificationPolicy {
    #[default]
    Keep,
    Suppress,
}

/// What a mode wants the shell (bar/panels) to do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShellVisibility {
    #[default]
    Keep,
    Minimal,
    Hidden,
}

/// Compositor/shell intent of a mode. `None` means "leave as the user
/// configured it" — the safe default for every field.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeEffects {
    /// `Some(false)` disables animations, `Some(true)` forces them on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animations: Option<bool>,
    /// Window gaps in logical pixels, 0..=64.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gaps: Option<i64>,
    #[serde(default)]
    pub notifications: NotificationPolicy,
    #[serde(default)]
    pub shell: ShellVisibility,
}

/// Freeze (pause, reversible) vs stop (terminate, state may be lost).
/// Deliberately no "kill" variant: SIGKILL is never sent by modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProcessActionKind {
    Freeze,
    Stop,
}

impl ProcessActionKind {
    /// Human explanation shown in every plan, so the difference is
    /// never a surprise.
    pub fn explanation(self) -> &'static str {
        match self {
            ProcessActionKind::Freeze => {
                "freeze (SIGSTOP): the process is paused in place and resumes \
                 exactly where it was when the mode ends; nothing is lost"
            }
            ProcessActionKind::Stop => {
                "stop (SIGTERM): the process is asked to exit; unsaved state \
                 may be lost and Studio cannot restart it for you"
            }
        }
    }
}

/// One explicit, user-added process action. The PID is exact; the
/// label is only for display and is never used to find processes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessAction {
    pub label: String,
    pub pid: u32,
    pub action: ProcessActionKind,
    /// Required `true` before a `Stop` may execute. Freeze does not
    /// need it (fully reversible), but the plan still lists it.
    #[serde(default)]
    pub confirmed: bool,
}

/// A desktop mode profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeProfile {
    pub id: String,
    pub name: String,
    pub kind: ModeKind,
    pub description: String,
    #[serde(default)]
    pub effects: ModeEffects,
    /// Empty by default; only user-added exact-PID actions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub process_actions: Vec<ProcessAction>,
}

impl ModeProfile {
    pub fn validate(&self) -> Vec<ValidationError> {
        let mut errors = Vec::new();
        if self.id.trim().is_empty()
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            errors.push(ValidationError::new(
                "id",
                "must be a lowercase slug (a-z, 0-9, -)",
            ));
        }
        if self.name.trim().is_empty() {
            errors.push(ValidationError::new("name", "required"));
        }
        if let Some(gaps) = self.effects.gaps {
            if !(0..=64).contains(&gaps) {
                errors.push(ValidationError::new(
                    "effects.gaps",
                    "must be between 0 and 64 logical pixels",
                ));
            }
        }
        let mut seen_pids: Vec<u32> = Vec::new();
        for (i, action) in self.process_actions.iter().enumerate() {
            if action.pid <= 1 {
                errors.push(ValidationError::new(
                    format!("processActions[{i}].pid"),
                    "pid must be a real user process (> 1)",
                ));
            }
            if seen_pids.contains(&action.pid) {
                errors.push(ValidationError::new(
                    format!("processActions[{i}].pid"),
                    "duplicate pid in one mode",
                ));
            }
            seen_pids.push(action.pid);
            if action.label.trim().is_empty() {
                errors.push(ValidationError::new(
                    format!("processActions[{i}].label"),
                    "required, so plans can name what they touch",
                ));
            }
        }
        errors
    }
}

/// Built-in modes. Safe defaults: no process actions, notification
/// and shell intent only (binding `unknown` until verified).
pub fn builtin_modes() -> Vec<ModeProfile> {
    vec![
        ModeProfile {
            id: "gaming".into(),
            name: "Gaming".into(),
            kind: ModeKind::Gaming,
            description: "Animations off, no gaps, notifications suppressed; \
                          background apps can be frozen explicitly, never stopped by default."
                .into(),
            effects: ModeEffects {
                animations: Some(false),
                gaps: Some(0),
                notifications: NotificationPolicy::Suppress,
                shell: ShellVisibility::Minimal,
            },
            process_actions: Vec::new(),
        },
        ModeProfile {
            id: "focus".into(),
            name: "Focus".into(),
            kind: ModeKind::Focus,
            description: "Calm workspace: notifications suppressed, generous gaps, \
                          shell kept out of the way."
                .into(),
            effects: ModeEffects {
                animations: None,
                gaps: Some(24),
                notifications: NotificationPolicy::Suppress,
                shell: ShellVisibility::Minimal,
            },
            process_actions: Vec::new(),
        },
        ModeProfile {
            id: "presentation".into(),
            name: "Presentation".into(),
            kind: ModeKind::Presentation,
            description: "Clean screen for sharing: notifications suppressed, \
                          no gaps, shell hidden, animations kept smooth."
                .into(),
            effects: ModeEffects {
                animations: Some(true),
                gaps: Some(0),
                notifications: NotificationPolicy::Suppress,
                shell: ShellVisibility::Hidden,
            },
            process_actions: Vec::new(),
        },
    ]
}

/// One step of a mode transition plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeStep {
    pub id: String,
    pub description: String,
    /// `overlay`, `freeze`, `thaw`, `stop`, `intent`, `state`.
    pub kind: String,
    /// `verified`, `unknown` (intent without a verified binding) or
    /// `local` (Studio's own state/overlay file).
    pub binding: String,
    pub requires_confirmation: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

/// A transition plan: entering `to` (from `from`, if any) plus the
/// teardown that leaving it will perform. Planning never executes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModePlan {
    pub from_mode_id: Option<String>,
    pub to_mode_id: String,
    pub steps: Vec<ModeStep>,
    /// Exact reverse of the reversible steps, for clean teardown.
    pub teardown_steps: Vec<ModeStep>,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
}

/// Guard confirmations. Execution is refused unless every
/// confirmation the plan requires is present here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeGuard {
    #[serde(default = "default_true")]
    pub dry_run: bool,
    /// The user explicitly confirmed entering the mode (overlay write
    /// + any freeze actions).
    #[serde(default)]
    pub confirmed_enter: bool,
    /// PIDs whose `Stop` the user explicitly confirmed, one by one.
    #[serde(default)]
    pub confirmed_stop_pids: Vec<u32>,
}

fn default_true() -> bool {
    true
}

impl Default for ModeGuard {
    /// Safe default: dry-run, nothing confirmed.
    fn default() -> Self {
        Self {
            dry_run: true,
            confirmed_enter: false,
            confirmed_stop_pids: Vec::new(),
        }
    }
}

/// Plan entering `to` from `from` (teardown of `from` first when it
/// is still active). Pure; no I/O.
pub fn plan_mode_transition(from: Option<&ModeProfile>, to: &ModeProfile) -> ModePlan {
    let mut blockers = Vec::new();
    for e in to.validate() {
        blockers.push(format!("{}: {}", e.path, e.message));
    }
    let mut steps = Vec::new();
    let mut warnings = Vec::new();

    if let Some(from) = from {
        if from.id != to.id {
            steps.extend(teardown_steps(from));
        }
    }

    if to.effects.animations.is_some() || to.effects.gaps.is_some() {
        steps.push(ModeStep {
            id: "write-overlay".into(),
            description: "write the Studio overlay file (compositor live-reloads it); \
                          your main config is never edited"
                .into(),
            kind: "overlay".into(),
            binding: "local".into(),
            requires_confirmation: true,
            pid: None,
        });
    }
    if to.effects.notifications == NotificationPolicy::Suppress {
        warnings.push(
            "notification suppression is intent only: no verified shell binding yet \
             (unknown), so nothing will be sent to the shell"
                .into(),
        );
        steps.push(ModeStep {
            id: "notifications-suppress".into(),
            description: "suppress notifications (intent; binding unknown, not executed)".into(),
            kind: "intent".into(),
            binding: "unknown".into(),
            requires_confirmation: false,
            pid: None,
        });
    }
    if to.effects.shell != ShellVisibility::Keep {
        warnings.push(
            "shell visibility is intent only: no verified shell binding yet \
             (unknown), so the shell will not be touched"
                .into(),
        );
        steps.push(ModeStep {
            id: "shell-visibility".into(),
            description: "adjust shell visibility (intent; binding unknown, not executed)".into(),
            kind: "intent".into(),
            binding: "unknown".into(),
            requires_confirmation: false,
            pid: None,
        });
    }
    for action in &to.process_actions {
        steps.push(ModeStep {
            id: format!("{}-{}", action.action.id(), action.pid),
            description: format!(
                "{} {} (pid {}): {}",
                action.action.id(),
                action.label,
                action.pid,
                action.action.explanation()
            ),
            kind: action.action.id().into(),
            binding: "local".into(),
            requires_confirmation: action.action == ProcessActionKind::Stop,
            pid: Some(action.pid),
        });
        if action.action == ProcessActionKind::Stop && !action.confirmed {
            blockers.push(format!(
                "stop of {} (pid {}) is not confirmed; stopping is never implicit",
                action.label, action.pid
            ));
        }
    }
    steps.push(ModeStep {
        id: "record-state".into(),
        description: "record the active mode and frozen PIDs for clean teardown".into(),
        kind: "state".into(),
        binding: "local".into(),
        requires_confirmation: false,
        pid: None,
    });

    ModePlan {
        from_mode_id: from.map(|f| f.id.clone()),
        to_mode_id: to.id.clone(),
        teardown_steps: teardown_steps(to),
        steps,
        blockers,
        warnings,
    }
}

impl ProcessActionKind {
    pub fn id(self) -> &'static str {
        match self {
            ProcessActionKind::Freeze => "freeze",
            ProcessActionKind::Stop => "stop",
        }
    }
}

/// Teardown reverses entering, in reverse order: thaw what was
/// frozen (stopped processes cannot be un-stopped and are listed as
/// such), clear the overlay, clear state.
pub fn teardown_steps(mode: &ModeProfile) -> Vec<ModeStep> {
    let mut steps = Vec::new();
    for action in mode.process_actions.iter().rev() {
        match action.action {
            ProcessActionKind::Freeze => steps.push(ModeStep {
                id: format!("thaw-{}", action.pid),
                description: format!(
                    "thaw {} (pid {}): SIGCONT, resumes exactly where it paused",
                    action.label, action.pid
                ),
                kind: "thaw".into(),
                binding: "local".into(),
                requires_confirmation: false,
                pid: Some(action.pid),
            }),
            ProcessActionKind::Stop => steps.push(ModeStep {
                id: format!("stopped-{}", action.pid),
                description: format!(
                    "{} (pid {}) was stopped on entering; teardown cannot restart it",
                    action.label, action.pid
                ),
                kind: "intent".into(),
                binding: "unknown".into(),
                requires_confirmation: false,
                pid: Some(action.pid),
            }),
        }
    }
    if mode.effects.animations.is_some() || mode.effects.gaps.is_some() {
        steps.push(ModeStep {
            id: "clear-overlay".into(),
            description: "empty the Studio overlay file (compositor live-reloads back \
                          to your own config)"
                .into(),
            kind: "overlay".into(),
            binding: "local".into(),
            requires_confirmation: false,
            pid: None,
        });
    }
    steps.push(ModeStep {
        id: "clear-state".into(),
        description: "clear the recorded active-mode state".into(),
        kind: "state".into(),
        binding: "local".into(),
        requires_confirmation: false,
        pid: None,
    });
    steps
}

/// Recorded active mode, for teardown after a restart and stale
/// detection (frozen PIDs that no longer exist).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveModeState {
    pub mode_id: String,
    pub frozen_pids: Vec<u32>,
    /// Identity (start time + executable) per frozen pid, so thaw
    /// never signals a recycled PID (audit V9).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frozen_processes: Vec<FrozenProcess>,
    pub overlay_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrozenProcess {
    pub pid: u32,
    pub process_start_time: Option<String>,
    pub executable: Option<String>,
}

pub fn mode_state_path(state_dir: &Path) -> PathBuf {
    state_dir.join("active-mode.json")
}

pub fn read_active_mode(state_dir: &Path) -> Option<ActiveModeState> {
    read_active_mode_result(state_dir).ok().flatten()
}

/// Corrupt state is an error, not "no active mode" (audit V9):
/// frozen processes must not be forgotten because JSON broke.
pub fn read_active_mode_result(state_dir: &Path) -> Result<Option<ActiveModeState>, ProjectError> {
    let path = mode_state_path(state_dir);
    if !path.exists() {
        return Ok(None);
    }
    let text = crate::storage::read_string_bounded(&path, 64 * 1024).map_err(|e| {
        ProjectError::new(
            "MODE_STATE_CORRUPT",
            format!("active-mode state is unreadable: {}", e.message),
        )
    })?;
    serde_json::from_str(&text).map(Some).map_err(|e| {
        ProjectError::new(
            "MODE_STATE_CORRUPT",
            format!(
                "active-mode state is corrupt ({e}); frozen processes may still be recorded in {}",
                path.display()
            ),
        )
    })
}

fn write_active_mode(state_dir: &Path, state: &ActiveModeState) -> Result<(), ProjectError> {
    std::fs::create_dir_all(state_dir)
        .map_err(|e| ProjectError::new("MODE_STATE", format!("creating state dir: {e}")))?;
    let text = serde_json::to_string_pretty(state)
        .map_err(|e| ProjectError::new("MODE_STATE", e.to_string()))?;
    crate::storage::atomic_write(&mode_state_path(state_dir), &(text + "\n"))
}

fn clear_active_mode(state_dir: &Path) {
    let _ = std::fs::remove_file(mode_state_path(state_dir));
}

/// Process control seam. Exact PIDs only; mock in tests.
pub trait ModeProcessControl {
    fn freeze(&mut self, pid: u32) -> Result<(), ProjectError>;
    fn thaw(&mut self, pid: u32) -> Result<(), ProjectError>;
    fn stop(&mut self, pid: u32) -> Result<(), ProjectError>;
    fn is_alive(&mut self, pid: u32) -> bool;
    /// (start-time, executable) identity; mocks may fake it.
    fn identity(&mut self, pid: u32) -> Option<(String, String)> {
        crate::shell::process_identity(pid)
    }
}

/// Real control via `kill -STOP/-CONT/-TERM <exact pid>`, mirroring
/// the shell-switching posture. Never by name, never SIGKILL.
pub struct SystemModeControl;

impl SystemModeControl {
    fn signal(&mut self, sig: &str, pid: u32) -> Result<(), ProjectError> {
        if pid <= 1 {
            return Err(ProjectError::new(
                "MODE_PID",
                format!("refusing to signal pid {pid}"),
            ));
        }
        let status = Command::new("kill")
            .args([sig, &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| ProjectError::new("MODE_SIGNAL", format!("kill {sig} {pid}: {e}")))?;
        if status.success() || !self.is_alive(pid) {
            Ok(())
        } else {
            Err(ProjectError::new(
                "MODE_SIGNAL",
                format!("kill {sig} {pid} failed"),
            ))
        }
    }
}

impl ModeProcessControl for SystemModeControl {
    fn freeze(&mut self, pid: u32) -> Result<(), ProjectError> {
        self.signal("-STOP", pid)
    }
    fn thaw(&mut self, pid: u32) -> Result<(), ProjectError> {
        self.signal("-CONT", pid)
    }
    fn stop(&mut self, pid: u32) -> Result<(), ProjectError> {
        self.signal("-TERM", pid)
    }
    fn is_alive(&mut self, pid: u32) -> bool {
        pid > 1 && crate::shell::process_identity(pid).is_some()
    }
}

/// Result of entering or leaving a mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeReport {
    pub mode_id: String,
    pub dry_run: bool,
    pub executed: Vec<String>,
    pub skipped_unknown: Vec<String>,
    pub failures: Vec<String>,
    pub active_mode_id: Option<String>,
}

/// Enter a mode. `overlay_text` is rendered by an adapter; when
/// `overlay_path` is set it is written through the transactional
/// pipeline (backup + undo, ADR-006). Dry-run touches nothing.
pub fn enter_mode(
    control: &mut dyn ModeProcessControl,
    state_dir: &Path,
    to: &ModeProfile,
    overlay: Option<(&Path, &str)>,
    guard: &ModeGuard,
) -> Result<ModeReport, ProjectError> {
    let from_state = read_active_mode_result(state_dir)?;
    let from_profile = from_state
        .as_ref()
        .and_then(|s| builtin_modes().into_iter().find(|m| m.id == s.mode_id));
    let plan = plan_mode_transition(from_profile.as_ref(), to);
    let mut report = ModeReport {
        mode_id: to.id.clone(),
        dry_run: guard.dry_run,
        executed: Vec::new(),
        skipped_unknown: Vec::new(),
        failures: Vec::new(),
        active_mode_id: from_state.as_ref().map(|s| s.mode_id.clone()),
    };
    if !plan.blockers.is_empty() {
        return Err(ProjectError::new("MODE_BLOCKED", plan.blockers.join("; ")));
    }
    if guard.dry_run {
        report.executed = plan
            .steps
            .iter()
            .map(|s| format!("dry-run:{}", s.id))
            .collect();
        return Ok(report);
    }
    if !guard.confirmed_enter {
        return Err(ProjectError::new(
            "MODE_CONFIRMATION_REQUIRED",
            "entering a mode needs explicit confirmation",
        ));
    }
    for action in &to.process_actions {
        if action.action == ProcessActionKind::Stop
            && !guard.confirmed_stop_pids.contains(&action.pid)
        {
            return Err(ProjectError::new(
                "MODE_STOP_NOT_CONFIRMED",
                format!(
                    "stop of {} (pid {}) needs its own explicit confirmation",
                    action.label, action.pid
                ),
            ));
        }
    }

    // Clean teardown of the previous mode first (thaw + overlay).
    // Re-entering the same mode keeps previously frozen pids in the
    // recorded set (union), never overwriting them away (audit V9).
    let mut carried_frozen: Vec<FrozenProcess> = Vec::new();
    if let Some(state) = &from_state {
        if state.mode_id != to.id {
            let td = teardown(control, state_dir, state);
            report.executed.extend(td.executed);
            report.failures.extend(td.failures);
        } else {
            carried_frozen = state.frozen_processes.clone();
            for pid in &state.frozen_pids {
                if !carried_frozen.iter().any(|f| f.pid == *pid) {
                    carried_frozen.push(FrozenProcess {
                        pid: *pid,
                        process_start_time: None,
                        executable: None,
                    });
                }
            }
        }
    }

    // Record state BEFORE any irreversible step (overlay write,
    // freeze, stop), with identities captured now. If a later step
    // fails, teardown can still find and thaw everything.
    let mut intended_frozen = carried_frozen.clone();
    for action in &to.process_actions {
        if action.action == ProcessActionKind::Freeze
            && !intended_frozen.iter().any(|f| f.pid == action.pid)
        {
            let identity = control.identity(action.pid);
            intended_frozen.push(FrozenProcess {
                pid: action.pid,
                process_start_time: identity.as_ref().map(|(s, _)| s.clone()),
                executable: identity.map(|(_, e)| e),
            });
        }
    }
    write_active_mode(
        state_dir,
        &ActiveModeState {
            mode_id: to.id.clone(),
            frozen_pids: intended_frozen.iter().map(|f| f.pid).collect(),
            frozen_processes: intended_frozen.clone(),
            overlay_path: overlay
                .map(|(p, _)| p.display().to_string())
                .or_else(|| from_state.as_ref().and_then(|s| s.overlay_path.clone())),
        },
    )?;
    report.executed.push("record-state".into());

    if let Some((path, text)) = overlay {
        match write_overlay(path, text) {
            Ok(()) => report.executed.push("write-overlay".into()),
            Err(e) => {
                // State (incl. carried frozen pids) is already
                // recorded; report the failure instead of losing
                // the report through `?` (audit V9).
                report.failures.push(format!(
                    "writing overlay failed: {}; mode state was recorded so teardown can clean up",
                    e.message
                ));
                report.active_mode_id = Some(to.id.clone());
                return Ok(report);
            }
        }
    }
    for step in &plan.steps {
        if step.binding == "unknown" {
            report.skipped_unknown.push(step.id.clone());
        }
    }
    let mut frozen: Vec<FrozenProcess> = carried_frozen;
    for action in &to.process_actions {
        // Identity must still match what was recorded moments ago;
        // a pid that vanished/recycled in between is not signalled.
        if let Some(recorded) = intended_frozen.iter().find(|f| f.pid == action.pid) {
            if let (Some(start), Some(exe)) = (&recorded.process_start_time, &recorded.executable) {
                match control.identity(action.pid) {
                    Some((current_start, current_exe))
                        if current_start == *start && current_exe == *exe => {}
                    _ => {
                        report.failures.push(format!(
                            "pid {} identity changed or process vanished; not signalling it",
                            action.pid
                        ));
                        continue;
                    }
                }
            }
        }
        match action.action {
            ProcessActionKind::Freeze => match control.freeze(action.pid) {
                Ok(()) => {
                    if !frozen.iter().any(|f| f.pid == action.pid) {
                        if let Some(recorded) = intended_frozen.iter().find(|f| f.pid == action.pid)
                        {
                            frozen.push(recorded.clone());
                        }
                    }
                    report.executed.push(format!("freeze-{}", action.pid));
                }
                Err(e) => report.failures.push(e.message),
            },
            ProcessActionKind::Stop => match control.stop(action.pid) {
                Ok(()) => report.executed.push(format!("stop-{}", action.pid)),
                Err(e) => report.failures.push(e.message),
            },
        }
    }
    // Final state: only pids actually frozen (plus carried ones).
    write_active_mode(
        state_dir,
        &ActiveModeState {
            mode_id: to.id.clone(),
            frozen_pids: frozen.iter().map(|f| f.pid).collect(),
            frozen_processes: frozen,
            overlay_path: overlay
                .map(|(p, _)| p.display().to_string())
                .or_else(|| from_state.as_ref().and_then(|s| s.overlay_path.clone())),
        },
    )?;
    report.active_mode_id = Some(to.id.clone());
    Ok(report)
}

/// Leave the active mode: thaw everything recorded, empty the
/// overlay, clear state. Continues past failures and reports them.
pub fn leave_mode(
    control: &mut dyn ModeProcessControl,
    state_dir: &Path,
) -> Result<ModeReport, ProjectError> {
    let Some(state) = read_active_mode_result(state_dir)? else {
        return Ok(ModeReport {
            mode_id: String::new(),
            dry_run: false,
            executed: Vec::new(),
            skipped_unknown: Vec::new(),
            failures: Vec::new(),
            active_mode_id: None,
        });
    };
    Ok(teardown(control, state_dir, &state))
}

fn teardown(
    control: &mut dyn ModeProcessControl,
    state_dir: &Path,
    state: &ActiveModeState,
) -> ModeReport {
    let mut report = ModeReport {
        mode_id: state.mode_id.clone(),
        dry_run: false,
        executed: Vec::new(),
        skipped_unknown: Vec::new(),
        failures: Vec::new(),
        active_mode_id: None,
    };
    for pid in state.frozen_pids.iter().rev() {
        if let Some(recorded) = state.frozen_processes.iter().find(|f| f.pid == *pid) {
            if let (Some(start), Some(exe)) = (&recorded.process_start_time, &recorded.executable) {
                match control.identity(*pid) {
                    Some((current_start, current_exe))
                        if current_start == *start && current_exe == *exe => {}
                    _ => {
                        report.failures.push(format!(
                            "frozen pid {pid} identity no longer matches (recycled or gone); not signalling it"
                        ));
                        continue;
                    }
                }
            }
        }
        if !control.is_alive(*pid) {
            report.failures.push(format!(
                "frozen pid {pid} no longer exists; nothing to thaw"
            ));
            continue;
        }
        match control.thaw(*pid) {
            Ok(()) => report.executed.push(format!("thaw-{pid}")),
            Err(e) => report.failures.push(e.message),
        }
    }
    if let Some(path) = &state.overlay_path {
        match write_overlay(Path::new(path), "") {
            Ok(()) => report.executed.push("clear-overlay".into()),
            Err(e) => report.failures.push(e.message),
        }
    }
    clear_active_mode(state_dir);
    report.executed.push("clear-state".into());
    report
}

/// Write Studio's own overlay file transactionally (backup, manifest,
/// undo) into its parent directory. Only the overlay file itself is
/// ever written; the user's main config is untouched.
fn write_overlay(path: &Path, text: &str) -> Result<(), ProjectError> {
    let parent = path
        .parent()
        .ok_or_else(|| ProjectError::new("MODE_OVERLAY", "overlay path has no parent directory"))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| ProjectError::new("MODE_OVERLAY", "overlay path has no file name"))?;
    std::fs::create_dir_all(parent)
        .map_err(|e| ProjectError::new("MODE_OVERLAY", format!("creating overlay dir: {e}")))?;
    let mut warnings = Vec::new();
    let file = crate::theme_engine::plan_file(parent, name, text.to_string(), None, &mut warnings)?;
    let plan = crate::theme_engine::ExportPlan {
        adapter_id: "scarlix.modes".into(),
        adapter_version: crate::VERSION.into(),
        project_id: "scarlix.modes".into(),
        project_name: "Desktop mode overlay".into(),
        project_version: crate::VERSION.into(),
        format_version: "1.0.0".into(),
        dest_dir: parent.display().to_string(),
        files: vec![file],
        warnings,
    };
    // The overlay is Studio's own file; replacing it is the confirmed
    // mode action itself, and the transaction keeps a backup + undo.
    crate::theme_engine::apply_export_plan(&plan, true, &|_| Ok(()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct MockControl {
        calls: Vec<String>,
        alive: Vec<u32>,
        fail_pids: Vec<u32>,
    }
    impl ModeProcessControl for MockControl {
        fn freeze(&mut self, pid: u32) -> Result<(), ProjectError> {
            self.calls.push(format!("freeze:{pid}"));
            if self.fail_pids.contains(&pid) {
                Err(ProjectError::new("MOCK", format!("freeze {pid} failed")))
            } else {
                Ok(())
            }
        }
        fn thaw(&mut self, pid: u32) -> Result<(), ProjectError> {
            self.calls.push(format!("thaw:{pid}"));
            Ok(())
        }
        fn stop(&mut self, pid: u32) -> Result<(), ProjectError> {
            self.calls.push(format!("stop:{pid}"));
            Ok(())
        }
        fn is_alive(&mut self, pid: u32) -> bool {
            self.alive.contains(&pid)
        }
        fn identity(&mut self, pid: u32) -> Option<(String, String)> {
            if self.alive.contains(&pid) {
                Some((format!("start-{pid}"), "/bin/mock".into()))
            } else {
                None
            }
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("scarlix-modes-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn builtins_are_safe_by_default() {
        let modes = builtin_modes();
        assert_eq!(modes.len(), 3);
        for mode in &modes {
            assert!(
                mode.process_actions.is_empty(),
                "{} must not touch processes",
                mode.id
            );
            assert_eq!(mode.validate(), vec![]);
            let plan = plan_mode_transition(None, mode);
            assert!(plan.blockers.is_empty());
            assert!(plan
                .steps
                .iter()
                .all(|s| s.kind != "stop" && s.kind != "freeze"));
            // Notification/shell intent is honest unknown, never executed.
            assert!(plan
                .steps
                .iter()
                .filter(|s| s.kind == "intent")
                .all(|s| s.binding == "unknown"));
        }
    }

    #[test]
    fn freeze_and_stop_semantics_are_spelled_out() {
        assert!(ProcessActionKind::Freeze
            .explanation()
            .contains("nothing is lost"));
        assert!(ProcessActionKind::Stop
            .explanation()
            .contains("may be lost"));
        let mut mode = builtin_modes()[0].clone();
        mode.process_actions = vec![
            ProcessAction {
                label: "browser".into(),
                pid: 4242,
                action: ProcessActionKind::Freeze,
                confirmed: false,
            },
            ProcessAction {
                label: "chat".into(),
                pid: 4243,
                action: ProcessActionKind::Stop,
                confirmed: false,
            },
        ];
        let plan = plan_mode_transition(None, &mode);
        // Unconfirmed stop blocks the whole plan.
        assert_eq!(plan.blockers.len(), 1);
        assert!(plan
            .steps
            .iter()
            .any(|s| s.id == "freeze-4242" && !s.requires_confirmation));
        assert!(plan
            .steps
            .iter()
            .any(|s| s.id == "stop-4243" && s.requires_confirmation));
        // Teardown thaws in reverse and admits stop is irreversible.
        let td = &plan.teardown_steps;
        assert_eq!(td[0].id, "stopped-4243");
        assert_eq!(td[1].id, "thaw-4242");
    }

    #[test]
    fn dry_run_touches_nothing_and_guards_hold() {
        let dir = temp_dir("dry");
        let mode = builtin_modes()[0].clone();
        let mut control = MockControl::default();
        let report = enter_mode(&mut control, &dir, &mode, None, &ModeGuard::default()).unwrap();
        assert!(report.dry_run);
        assert!(control.calls.is_empty());
        assert!(read_active_mode(&dir).is_none());

        let guard = ModeGuard {
            dry_run: false,
            confirmed_enter: false,
            confirmed_stop_pids: vec![],
        };
        assert_eq!(
            enter_mode(&mut control, &dir, &mode, None, &guard)
                .unwrap_err()
                .code,
            "MODE_CONFIRMATION_REQUIRED"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enter_freezes_leave_thaws_and_overlay_roundtrips() {
        let dir = temp_dir("roundtrip");
        let overlay = dir.join("scarlix-overlay.kdl");
        let mut mode = builtin_modes()[0].clone();
        mode.process_actions = vec![ProcessAction {
            label: "browser".into(),
            pid: 4242,
            action: ProcessActionKind::Freeze,
            confirmed: false,
        }];
        let mut control = MockControl {
            alive: vec![4242],
            ..Default::default()
        };
        let guard = ModeGuard {
            dry_run: false,
            confirmed_enter: true,
            confirmed_stop_pids: vec![],
        };
        let report = enter_mode(
            &mut control,
            &dir,
            &mode,
            Some((&overlay, "animations {\n    off\n}\n")),
            &guard,
        )
        .unwrap();
        assert_eq!(report.active_mode_id.as_deref(), Some("gaming"));
        assert!(report
            .skipped_unknown
            .contains(&"notifications-suppress".to_string()));
        assert_eq!(
            std::fs::read_to_string(&overlay).unwrap(),
            "animations {\n    off\n}\n"
        );
        assert_eq!(read_active_mode(&dir).unwrap().frozen_pids, vec![4242]);

        let left = leave_mode(&mut control, &dir).unwrap();
        assert_eq!(left.active_mode_id, None);
        assert_eq!(control.calls, vec!["freeze:4242", "thaw:4242"]);
        assert_eq!(std::fs::read_to_string(&overlay).unwrap(), "");
        assert!(read_active_mode(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stop_needs_its_own_confirmation_even_when_confirmed_in_profile() {
        let dir = temp_dir("stop");
        let mut mode = builtin_modes()[0].clone();
        mode.process_actions = vec![ProcessAction {
            label: "chat".into(),
            pid: 4243,
            action: ProcessActionKind::Stop,
            confirmed: true,
        }];
        let mut control = MockControl::default();
        let guard = ModeGuard {
            dry_run: false,
            confirmed_enter: true,
            confirmed_stop_pids: vec![],
        };
        assert_eq!(
            enter_mode(&mut control, &dir, &mode, None, &guard)
                .unwrap_err()
                .code,
            "MODE_STOP_NOT_CONFIRMED"
        );
        assert!(control.calls.is_empty());
        let guard = ModeGuard {
            confirmed_stop_pids: vec![4243],
            ..guard
        };
        enter_mode(&mut control, &dir, &mode, None, &guard).unwrap();
        assert_eq!(control.calls, vec!["stop:4243"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn teardown_continues_past_dead_frozen_pid() {
        let dir = temp_dir("stale");
        write_active_mode(
            &dir,
            &ActiveModeState {
                mode_id: "gaming".into(),
                frozen_pids: vec![1111, 2222],
                frozen_processes: Vec::new(),
                overlay_path: None,
            },
        )
        .unwrap();
        let mut control = MockControl {
            alive: vec![2222],
            ..Default::default()
        };
        let report = leave_mode(&mut control, &dir).unwrap();
        assert_eq!(control.calls, vec!["thaw:2222"]);
        assert_eq!(report.failures.len(), 1);
        assert!(read_active_mode(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_profiles_are_rejected() {
        let mut mode = builtin_modes()[0].clone();
        mode.effects.gaps = Some(500);
        mode.process_actions = vec![ProcessAction {
            label: "".into(),
            pid: 1,
            action: ProcessActionKind::Freeze,
            confirmed: false,
        }];
        assert_eq!(mode.validate().len(), 3);
    }
}
