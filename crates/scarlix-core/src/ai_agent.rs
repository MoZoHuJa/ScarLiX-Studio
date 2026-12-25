//! AI agent interface (Milestone M3) over the Milestone F provider
//! abstraction.
//!
//! An external agent (or Studio's own assistant) discovers what it
//! may do through [`agent_info`]: operations, parameter bounds and
//! safety rules, all machine-readable. The pipeline is fixed and
//! enforced here, not by convention:
//!
//! 1. **Verify** — model output is untrusted input; it is parsed and
//!    validated with the same validators as human input, plus a
//!    contrast floor for text on background.
//! 2. **Diff** — the proposal is shown as a per-token diff against
//!    the current theme; nothing is applied silently.
//! 3. **Approval** — applying requires an approval bound to the exact
//!    proposal content hash. Editing the proposal after approval (or
//!    approving a different one) invalidates the approval.
//! 4. **Apply** — returns the approved tokens to the caller's normal
//!    save flow. This module never writes files and never calls a
//!    provider itself; generation stays behind the consent gate in
//!    [`crate::ai::generate_theme_proposal`].
//!
//! Keys come from the environment only (Milestone F rule, unchanged).
//! Tests use mock providers; no test makes a real AI call.

use serde::{Deserialize, Serialize};

use crate::ai::{proposal_from_response, AiResponse, ThemeProposal};
use crate::palette::contrast_ratio;
use crate::theme::ThemeTokens;
use crate::theme_engine::{canonical_tokens_json, content_hash, TokenDiff};
use crate::validate::ValidationError;

/// Minimum WCAG contrast for text on background in an AI proposal.
/// Below this the proposal is rejected at verify time, however
/// pretty the model thinks it is.
pub const MIN_TEXT_CONTRAST: f64 = 4.5;

/// One parameter bound in the discovery document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParameterBound {
    pub name: String,
    /// `string`, `number`, `integer`, `boolean`.
    pub value_type: String,
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<usize>,
    pub description: String,
}

/// One operation an agent may request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentOperation {
    pub id: String,
    pub description: String,
    pub parameters: Vec<ParameterBound>,
    /// Whether the operation can change anything (vs read-only).
    pub mutating: bool,
    /// Whether explicit user consent/approval is required first.
    pub requires_approval: bool,
}

/// The `agent-info` discovery document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub format: String,
    pub format_version: String,
    pub studio_version: String,
    pub operations: Vec<AgentOperation>,
    pub safety_rules: Vec<String>,
    /// Validated export formats an agent may request (Milestone J).
    pub export_formats: Vec<String>,
}

fn bound(
    name: &str,
    value_type: &str,
    required: bool,
    min: Option<f64>,
    max: Option<f64>,
    max_length: Option<usize>,
    description: &str,
) -> ParameterBound {
    ParameterBound {
        name: name.into(),
        value_type: value_type.into(),
        required,
        min,
        max,
        max_length,
        description: description.into(),
    }
}

/// Discovery document. Deterministic; safe to hand to any agent.
pub fn agent_info() -> AgentInfo {
    AgentInfo {
        format: "scarlix.agent-info".into(),
        format_version: "1.0.0".into(),
        studio_version: crate::VERSION.into(),
        operations: vec![
            AgentOperation {
                id: "theme.propose".into(),
                description: "Ask the configured provider for a theme proposal. \
                              Returns a verified proposal with a diff; applies nothing."
                    .into(),
                parameters: vec![
                    bound("brief", "string", true, None, None, Some(8192),
                          "What the theme should feel like"),
                    bound("temperature", "number", false, Some(0.0), Some(1.0), None,
                          "Sampling temperature; bounded below the provider maximum"),
                    bound("maxTokens", "integer", false, Some(256.0), Some(2048.0), None,
                          "Response budget"),
                ],
                mutating: false,
                requires_approval: true,
            },
            AgentOperation {
                id: "theme.verify".into(),
                description: "Verify candidate tokens (schema, roles, contrast floor) \
                              and diff them against the current theme."
                    .into(),
                parameters: vec![bound(
                    "tokensJson", "string", true, None, None, Some(65_536),
                    "Candidate theme tokens as JSON",
                )],
                mutating: false,
                requires_approval: false,
            },
            AgentOperation {
                id: "theme.applyApproved".into(),
                description: "Apply a previously verified proposal. The approval must \
                              match the exact proposal hash; the result goes through \
                              the normal project save flow."
                    .into(),
                parameters: vec![bound(
                    "proposalHash", "string", true, None, None, Some(128),
                    "Hash of the approved proposal content",
                )],
                mutating: true,
                requires_approval: true,
            },
            AgentOperation {
                id: "theme.export".into(),
                description: "Plan a validated export of the current theme in a known \
                              format. Planning only; writing needs the export approval."
                    .into(),
                parameters: vec![bound(
                    "format", "string", true, None, None, Some(64),
                    "One of exportFormats",
                )],
                mutating: false,
                requires_approval: false,
            },
        ],
        safety_rules: vec![
            "API keys are read from environment variables only; never stored, logged or returned.".into(),
            "Cloud providers require HTTPS and per-request consent with an exact preview.".into(),
            "Model output is untrusted: it is verified and diffed before any approval.".into(),
            "Approval is bound to the proposal content hash; a changed proposal needs new approval.".into(),
            "No operation executes code, writes live configuration, or signals processes.".into(),
            "Exports are validated plans (ADR-004); applying them is a separate approval.".into(),
        ],
        export_formats: crate::export_formats::export_formats()
            .into_iter()
            .map(|f| f.id)
            .collect(),
    }
}

/// Validate agent-supplied parameters against the discovery bounds.
/// Unknown operations and unknown parameters are refused, so an agent
/// cannot smuggle options past the interface.
pub fn validate_agent_request(
    operation_id: &str,
    params: &serde_json::Value,
) -> Vec<ValidationError> {
    let info = agent_info();
    let Some(op) = info.operations.iter().find(|o| o.id == operation_id) else {
        return vec![ValidationError::new(
            "operation",
            format!("unknown operation {operation_id:?}; see agent-info"),
        )];
    };
    let Some(obj) = params.as_object() else {
        return vec![ValidationError::new("params", "must be a JSON object")];
    };
    let mut errors = Vec::new();
    for key in obj.keys() {
        if !op.parameters.iter().any(|p| &p.name == key) {
            errors.push(ValidationError::new(
                format!("params.{key}"),
                "unknown parameter for this operation",
            ));
        }
    }
    for param in &op.parameters {
        match obj.get(&param.name) {
            None => {
                if param.required {
                    errors.push(ValidationError::new(
                        format!("params.{}", param.name),
                        "required",
                    ));
                }
            }
            Some(value) => {
                let path = format!("params.{}", param.name);
                match param.value_type.as_str() {
                    "string" => match value.as_str() {
                        None => errors.push(ValidationError::new(path, "must be a string")),
                        Some(s) => {
                            if let Some(max) = param.max_length {
                                if s.len() > max {
                                    errors.push(ValidationError::new(
                                        path,
                                        format!("exceeds {max} bytes"),
                                    ));
                                }
                            }
                        }
                    },
                    "number" | "integer" => match value.as_f64() {
                        None => errors.push(ValidationError::new(path, "must be a number")),
                        Some(v) => {
                            if param.value_type == "integer" && v.fract() != 0.0 {
                                errors
                                    .push(ValidationError::new(path.clone(), "must be an integer"));
                            }
                            if let Some(min) = param.min {
                                if v < min {
                                    errors.push(ValidationError::new(
                                        path.clone(),
                                        format!("must be at least {min}"),
                                    ));
                                }
                            }
                            if let Some(max) = param.max {
                                if v > max {
                                    errors.push(ValidationError::new(
                                        path,
                                        format!("must be at most {max}"),
                                    ));
                                }
                            }
                        }
                    },
                    "boolean" if !value.is_boolean() => {
                        errors.push(ValidationError::new(path, "must be a boolean"));
                    }
                    "boolean" => {}
                    _ => {}
                }
            }
        }
    }
    errors
}

/// A verified proposal ready for the diff/approval steps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedProposal {
    pub valid: bool,
    pub issues: Vec<ValidationError>,
    pub diff: Vec<TokenDiff>,
    /// Content hash the approval binds to. Empty when invalid.
    pub proposal_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<ThemeTokens>,
}

/// Verify candidate tokens: schema/roles via the normal validator,
/// plus the text-contrast floor. Diff against `current` when given.
pub fn verify_tokens(candidate: &ThemeTokens, current: Option<&ThemeTokens>) -> VerifiedProposal {
    let mut issues = candidate.validate();
    if issues.is_empty() {
        if let (Some(text), Some(bg)) = (
            candidate.colors.get("text"),
            candidate.colors.get("background"),
        ) {
            match contrast_ratio(text, bg) {
                Some(ratio) if ratio < MIN_TEXT_CONTRAST => {
                    issues.push(ValidationError::new(
                        "colors.text",
                        format!(
                            "contrast {ratio:.2} on background is below the {MIN_TEXT_CONTRAST} floor"
                        ),
                    ));
                }
                None => issues.push(ValidationError::new(
                    "colors.text",
                    "contrast could not be computed",
                )),
                _ => {}
            }
        }
    }
    let valid = issues.is_empty();
    let diff = match (valid, current) {
        (true, Some(current)) => crate::theme_engine::diff_tokens_pub(current, candidate),
        _ => Vec::new(),
    };
    VerifiedProposal {
        valid,
        issues,
        diff,
        proposal_hash: if valid {
            content_hash(&canonical_tokens_json(candidate))
        } else {
            String::new()
        },
        tokens: if valid { Some(candidate.clone()) } else { None },
    }
}

/// Verify a provider response end-to-end (parse → validate →
/// contrast → diff). The Milestone F parser does the extraction;
/// this adds the contrast floor and the approval hash.
pub fn verify_proposal(
    response: &AiResponse,
    current: Option<&ThemeTokens>,
) -> (ThemeProposal, VerifiedProposal) {
    let proposal = proposal_from_response(response, current);
    let verified = match &proposal.tokens {
        Some(tokens) => verify_tokens(tokens, current),
        None => VerifiedProposal {
            valid: false,
            issues: proposal.issues.clone(),
            diff: Vec::new(),
            proposal_hash: String::new(),
            tokens: None,
        },
    };
    (proposal, verified)
}

/// User approval of one exact proposal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalApproval {
    pub proposal_hash: String,
    pub approved: bool,
}

/// Apply step: returns the tokens only when the proposal is valid
/// and the approval matches its exact content hash. The caller then
/// saves through the normal project flow; nothing is written here.
pub fn apply_approved(
    verified: &VerifiedProposal,
    approval: &ProposalApproval,
) -> Result<ThemeTokens, ValidationError> {
    if !verified.valid {
        return Err(ValidationError::new(
            "proposal",
            "an invalid proposal cannot be applied",
        ));
    }
    if !approval.approved {
        return Err(ValidationError::new(
            "approval",
            "explicit approval is required before applying an AI proposal",
        ));
    }
    // Recompute the hash from the tokens and re-run verification
    // (including the contrast floor): a fabricated VerifiedProposal
    // with valid=true and a matching arbitrary hash must not apply
    // (audit V3).
    let tokens = verified
        .tokens
        .as_ref()
        .ok_or_else(|| ValidationError::new("proposal", "verified proposal carries no tokens"))?;
    let reverified = verify_tokens(tokens, None);
    if !reverified.valid {
        return Err(ValidationError::new(
            "proposal",
            "proposal no longer passes verification (schema/contrast)",
        ));
    }
    if reverified.proposal_hash != verified.proposal_hash {
        return Err(ValidationError::new(
            "approval.proposalHash",
            "proposal hash does not match its tokens; it was changed after verification",
        ));
    }
    if approval.proposal_hash != verified.proposal_hash {
        return Err(ValidationError::new(
            "approval.proposalHash",
            "approval does not match this proposal; it changed after approval or a \
             different proposal was approved",
        ));
    }
    Ok(tokens.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{
        generate_theme_proposal, AiCapabilities, AiError, AiProvider, AiProviderKind, AiRequest,
    };

    fn tokens() -> ThemeTokens {
        ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap()
    }

    struct MockProvider {
        content: String,
    }
    impl AiProvider for MockProvider {
        fn id(&self) -> &str {
            "mock"
        }
        fn capabilities(&self) -> AiCapabilities {
            AiCapabilities {
                provider_id: "mock".into(),
                kind: AiProviderKind::Local,
                endpoint: "http://127.0.0.1:9/v1".into(),
                model: "mock".into(),
                streaming: false,
                structured_json: true,
                requires_consent: true,
                api_key_configured: false,
                api_key_source: None,
                warnings: vec![],
            }
        }
        fn generate(&self, _request: &AiRequest) -> Result<AiResponse, AiError> {
            Ok(AiResponse {
                provider_id: "mock".into(),
                model: "mock".into(),
                content: self.content.clone(),
                finish_reason: Some("stop".into()),
            })
        }
    }

    #[test]
    fn agent_info_is_discoverable_and_bounded() {
        let info = agent_info();
        assert_eq!(info.format, "scarlix.agent-info");
        assert!(info
            .operations
            .iter()
            .any(|o| o.id == "theme.propose" && o.requires_approval));
        assert!(!info.export_formats.is_empty());
        assert!(info.safety_rules.iter().any(|r| r.contains("environment")));
    }

    #[test]
    fn parameter_bounds_are_enforced() {
        assert!(validate_agent_request(
            "theme.propose",
            &serde_json::json!({"brief": "dark forest", "temperature": 0.7})
        )
        .is_empty());
        // Out-of-bound temperature, unknown parameter, missing brief,
        // unknown operation: all refused.
        assert_eq!(
            validate_agent_request(
                "theme.propose",
                &serde_json::json!({"brief": "x", "temperature": 1.9})
            )
            .len(),
            1
        );
        assert_eq!(
            validate_agent_request(
                "theme.propose",
                &serde_json::json!({"brief": "x", "shell": "rm -rf"})
            )
            .len(),
            1
        );
        assert_eq!(
            validate_agent_request("theme.propose", &serde_json::json!({})).len(),
            1
        );
        assert_eq!(
            validate_agent_request("system.exec", &serde_json::json!({})).len(),
            1
        );
        assert_eq!(
            validate_agent_request(
                "theme.propose",
                &serde_json::json!({"brief": "x", "maxTokens": 99999})
            )
            .len(),
            1
        );
    }

    #[test]
    fn verify_diff_approve_apply_pipeline_with_mock() {
        let current = tokens();
        let mut candidate = current.clone();
        candidate.colors.insert("primary".into(), "#7FB069".into());
        let provider = MockProvider {
            content: canonical_tokens_json(&candidate),
        };
        // Consent gate still applies before any provider call.
        assert!(generate_theme_proposal(&provider, "greener", Some(&current), false).is_err());
        let proposal = generate_theme_proposal(&provider, "greener", Some(&current), true).unwrap();
        assert!(proposal.valid);

        let response = AiResponse {
            provider_id: "mock".into(),
            model: "mock".into(),
            content: canonical_tokens_json(&candidate),
            finish_reason: None,
        };
        let (_p, verified) = verify_proposal(&response, Some(&current));
        assert!(verified.valid);
        assert!(verified.diff.iter().any(|d| d.path == "colors.primary"));
        assert!(!verified.proposal_hash.is_empty());

        // No approval, wrong hash: refused. Exact approval: applied.
        assert!(apply_approved(
            &verified,
            &ProposalApproval {
                proposal_hash: verified.proposal_hash.clone(),
                approved: false
            }
        )
        .is_err());
        assert!(apply_approved(
            &verified,
            &ProposalApproval {
                proposal_hash: "deadbeef".into(),
                approved: true
            }
        )
        .is_err());
        let applied = apply_approved(
            &verified,
            &ProposalApproval {
                proposal_hash: verified.proposal_hash.clone(),
                approved: true,
            },
        )
        .unwrap();
        assert_eq!(applied.colors["primary"], "#7FB069");
    }

    #[test]
    fn low_contrast_proposal_is_rejected_at_verify() {
        let mut candidate = tokens();
        let bg = candidate.colors["background"].clone();
        candidate.colors.insert("text".into(), bg);
        let verified = verify_tokens(&candidate, None);
        assert!(!verified.valid);
        assert!(verified
            .issues
            .iter()
            .any(|i| i.message.contains("contrast")));
        assert!(verified.proposal_hash.is_empty());
    }
}
