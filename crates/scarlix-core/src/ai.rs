//! AI Engine (guide section 13, Milestone F): provider abstraction,
//! an OpenAI-compatible HTTP provider used for both local endpoints
//! and cloud APIs, secret redaction, and the theme-proposal workflow.
//!
//! Safety rules enforced here, not trusted to callers:
//! - API keys are never stored in project files, configuration structs
//!   or logs. A provider config names an environment variable; the key
//!   is read from the environment at request time only.
//! - Nothing is sent anywhere by this module on its own: `generate`
//!   runs only when a caller explicitly invokes it, and the desktop
//!   shell additionally requires a per-request consent flag after
//!   showing the exact request content (see `preview_theme_request`).
//! - AI output is untrusted input. Theme proposals are parsed and run
//!   through the existing theme validator; an invalid proposal is
//!   reported with issues and is never applied automatically.
//! - Prompts and error messages pass through [`redact`] so secrets and
//!   home-directory paths do not leak into requests or logs.
//! - Requests have an overall timeout and responses a hard size cap.
//!
//! HTTP client choice: `ureq` (blocking, rustls). The core is
//! synchronous everywhere else (adapter trait, storage, export), so a
//! blocking client avoids pulling an async runtime into every caller;
//! reqwest would add tokio for no benefit at this scale.

use std::io::Read;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::theme::ThemeTokens;
use crate::theme_engine::{canonical_tokens_json, diff_tokens, TokenDiff};
use crate::validate::ValidationError;

pub const DEFAULT_TIMEOUT_SECS: u64 = 60;
pub const DEFAULT_MAX_RESPONSE_BYTES: usize = 1_048_576;
const MAX_PROMPT_BYTES: usize = 64 * 1024;
const MAX_BRIEF_BYTES: usize = 8 * 1024;

/// Structured AI error with a stable machine-readable code.
#[derive(Debug, Clone, PartialEq)]
pub struct AiError {
    pub code: &'static str,
    pub message: String,
}

impl AiError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: redact(&message.into()),
        }
    }

    fn config(message: impl Into<String>) -> Self {
        Self::new("AI_CONFIG_INVALID", message)
    }
}

impl std::fmt::Display for AiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for AiError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiProviderKind {
    /// User-run inference server (guide section 13.4). Plain HTTP is
    /// acceptable on loopback; a key over non-loopback HTTP is refused.
    Local,
    /// Hosted API. HTTPS is required; every request needs consent.
    Cloud,
}

/// Provider configuration as held by the UI. Contains no secret: the
/// API key, when needed, is named by environment variable only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProviderConfig {
    pub id: String,
    pub kind: AiProviderKind,
    /// Base URL of an OpenAI-compatible API, e.g.
    /// `http://127.0.0.1:1234/v1` or `https://api.openai.com/v1`.
    pub endpoint: String,
    pub model: String,
    /// Name of the environment variable holding the API key, if any.
    /// The key itself is never part of this struct.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    /// Account name in the OS credential store (Secret Service).
    /// Primary key source; `api_key_env` is the fallback. The key
    /// itself is never part of this struct.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential_account: Option<String>,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
    #[serde(default = "default_max_response")]
    pub max_response_bytes: usize,
}

fn default_timeout() -> u64 {
    DEFAULT_TIMEOUT_SECS
}

fn default_max_response() -> usize {
    DEFAULT_MAX_RESPONSE_BYTES
}

impl AiProviderConfig {
    /// Full validation for generation: a model must be selected.
    pub fn validate(&self) -> Result<(), AiError> {
        self.validate_inner(true)
    }

    /// Validation for a health check (`GET /models`) only. The model
    /// may be empty here: discovering which models an endpoint
    /// offers is the point of the check, and the built-in endpoint
    /// profiles ship with no model selected. Every other rule
    /// (endpoint shape, key-over-http refusal, timeouts) still
    /// applies.
    pub fn validate_for_health_check(&self) -> Result<(), AiError> {
        self.validate_inner(false)
    }

    fn validate_inner(&self, require_model: bool) -> Result<(), AiError> {
        if self.id.trim().is_empty() {
            return Err(AiError::config("provider id must not be empty"));
        }
        if require_model && self.model.trim().is_empty() {
            return Err(AiError::config("model must not be empty"));
        }
        let (scheme, host) = parse_endpoint(&self.endpoint)?;
        match self.kind {
            AiProviderKind::Cloud if scheme != "https" => {
                return Err(AiError::config("cloud provider endpoint must use https"));
            }
            _ => {}
        }
        if scheme == "http"
            && (self.api_key_env.is_some() || self.credential_account.is_some())
            && !is_loopback_host(&host)
        {
            return Err(AiError::new(
                "AI_INSECURE_ENDPOINT",
                "refusing to send an API key over plain http to a non-loopback host",
            ));
        }
        if let Some(account) = &self.credential_account {
            crate::ai_credentials::validate_account(account)?;
        }
        if let Some(env) = &self.api_key_env {
            if !is_secret_env_name(env) {
                return Err(AiError::config(format!(
                    "apiKeyEnv {env:?} must be an uppercase environment variable name containing a KEY, TOKEN or SECRET segment"
                )));
            }
        }
        if !(1..=300).contains(&self.timeout_secs) {
            return Err(AiError::config("timeoutSecs must be between 1 and 300"));
        }
        if !(1024..=4 * 1024 * 1024).contains(&self.max_response_bytes) {
            return Err(AiError::config(
                "maxResponseBytes must be between 1024 and 4194304",
            ));
        }
        Ok(())
    }

    /// Whether a key is available from the credential store or the
    /// named environment variable. The value is never returned,
    /// logged or serialized.
    pub fn api_key_configured(&self) -> bool {
        self.key_source().is_some()
    }

    /// Where the key would come from: "keyring" or "environment".
    pub fn key_source(&self) -> Option<&'static str> {
        self.key_source_with(&crate::ai_credentials::SecretServiceStore)
    }

    pub fn key_source_with(
        &self,
        store: &dyn crate::ai_credentials::CredentialStore,
    ) -> Option<&'static str> {
        crate::ai_credentials::resolve_key(
            store,
            self.credential_account.as_deref(),
            self.api_key_env.as_deref(),
        )
        .ok()
        .flatten()
        .map(|(_, source)| source)
    }

    fn api_key_with(
        &self,
        store: &dyn crate::ai_credentials::CredentialStore,
    ) -> Result<Option<String>, AiError> {
        match crate::ai_credentials::resolve_key(
            store,
            self.credential_account.as_deref(),
            self.api_key_env.as_deref(),
        )? {
            Some((value, _)) => Ok(Some(value)),
            None if self.api_key_env.is_some() || self.credential_account.is_some() => {
                Err(AiError::new(
                    "AI_API_KEY_MISSING",
                    "no API key in the OS credential store or the named environment variable",
                ))
            }
            None => Ok(None),
        }
    }
}

fn is_env_var_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && !name.chars().next().unwrap().is_ascii_digit()
}

fn is_loopback_host(host: &str) -> bool {
    // Parse as an IP address: a hostname like `127.evil.example` is
    // NOT loopback even though it starts with "127." (audit K3).
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if bare.eq_ignore_ascii_case("localhost") {
        return true;
    }
    bare.parse::<std::net::IpAddr>()
        .map(|ip| ip.is_loopback())
        .unwrap_or(false)
}

/// Secret-bearing environment variable names only: the name must
/// contain a KEY, TOKEN or SECRET segment, so a mistaken config
/// cannot send an unrelated environment value as a Bearer token
/// (audit V3).
pub(crate) fn is_secret_env_name(name: &str) -> bool {
    is_env_var_name(name)
        && name
            .split('_')
            .any(|segment| matches!(segment, "KEY" | "TOKEN" | "SECRET"))
}

/// Minimal endpoint parsing: scheme + host, rejecting userinfo and
/// fragments so credentials can never hide in a URL.
fn parse_endpoint(endpoint: &str) -> Result<(String, String), AiError> {
    let trimmed = endpoint.trim();
    let (scheme, rest) = trimmed
        .split_once("://")
        .ok_or_else(|| AiError::config(format!("endpoint {endpoint:?} must be an http(s) URL")))?;
    if scheme != "http" && scheme != "https" {
        return Err(AiError::config(format!(
            "endpoint scheme {scheme:?} is not http or https"
        )));
    }
    if rest.contains('@') {
        return Err(AiError::config(
            "endpoint must not contain userinfo/credentials",
        ));
    }
    if rest.contains('#') {
        return Err(AiError::config("endpoint must not contain a fragment"));
    }
    let authority = rest.split('/').next().unwrap_or("");
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        // IPv6 literal: [::1]:1234
        match stripped.split_once(']') {
            Some((inside, _)) => format!("[{inside}]"),
            None => return Err(AiError::config("endpoint has a malformed IPv6 host")),
        }
    } else {
        authority.split(':').next().unwrap_or("").to_string()
    };
    if host.is_empty() {
        return Err(AiError::config("endpoint has no host"));
    }
    Ok((scheme.to_string(), host))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiCapabilities {
    pub provider_id: String,
    pub kind: AiProviderKind,
    pub endpoint: String,
    pub model: String,
    pub streaming: bool,
    pub structured_json: bool,
    /// Cloud requests always need explicit per-request consent; the
    /// shell asks for local endpoints too, this flags the hard rule.
    pub requires_consent: bool,
    pub api_key_configured: bool,
    /// "keyring", "environment" or null. Never the key itself.
    pub api_key_source: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiRequest {
    pub system: String,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
}

impl AiRequest {
    pub fn validate(&self) -> Result<(), AiError> {
        if self.prompt.trim().is_empty() {
            return Err(AiError::new(
                "AI_REQUEST_INVALID",
                "prompt must not be empty",
            ));
        }
        if self.system.len() + self.prompt.len() > MAX_PROMPT_BYTES {
            return Err(AiError::new(
                "AI_REQUEST_INVALID",
                format!("request exceeds {MAX_PROMPT_BYTES} bytes"),
            ));
        }
        if let Some(t) = self.temperature {
            if !(0.0..=2.0).contains(&t) {
                return Err(AiError::new(
                    "AI_REQUEST_INVALID",
                    "temperature must be between 0 and 2",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiResponse {
    pub provider_id: String,
    pub model: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish_reason: Option<String>,
}

/// Provider contract (guide section 13.1). Synchronous like the rest
/// of the core; implementations must enforce their own timeout and
/// response-size limits and must not log secrets.
pub trait AiProvider: Send + Sync {
    fn id(&self) -> &str;
    fn capabilities(&self) -> AiCapabilities;
    fn generate(&self, request: &AiRequest) -> Result<AiResponse, AiError>;
}

/// OpenAI-compatible chat-completions client. The same code serves a
/// local inference server and a cloud API; only the configuration
/// (endpoint, model, key variable, consent rule) differs.
pub struct OpenAiCompatibleProvider {
    config: AiProviderConfig,
    store: Box<dyn crate::ai_credentials::CredentialStore>,
}

impl OpenAiCompatibleProvider {
    pub fn new(config: AiProviderConfig) -> Result<Self, AiError> {
        Self::with_store(config, Box::new(crate::ai_credentials::SecretServiceStore))
    }

    pub fn with_store(
        config: AiProviderConfig,
        store: Box<dyn crate::ai_credentials::CredentialStore>,
    ) -> Result<Self, AiError> {
        config.validate()?;
        Ok(Self { config, store })
    }

    /// Provider for a health check only: the model may be empty
    /// (see [`AiProviderConfig::validate_for_health_check`]).
    /// `generate` on such a provider still refuses with a
    /// structured `AI_CONFIG_INVALID` error instead of sending a
    /// request with no model.
    pub fn for_health_check(config: AiProviderConfig) -> Result<Self, AiError> {
        config.validate_for_health_check()?;
        Ok(Self {
            config,
            store: Box::new(crate::ai_credentials::SecretServiceStore),
        })
    }

    fn api_key(&self) -> Result<Option<String>, AiError> {
        self.config.api_key_with(self.store.as_ref())
    }

    pub fn config(&self) -> &AiProviderConfig {
        &self.config
    }

    fn url(&self, suffix: &str) -> String {
        let base = self.config.endpoint.trim().trim_end_matches('/');
        if base.ends_with(suffix) {
            base.to_string()
        } else {
            format!("{base}{suffix}")
        }
    }

    fn agent(&self) -> ureq::Agent {
        // ureq 3: no redirects (an Authorization header must never
        // follow a redirect to another origin) and HTTP status is
        // handled below so the bounded error excerpt is preserved.
        ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(self.config.timeout_secs)))
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .into()
    }

    fn read_response(&self, response: ureq::http::Response<ureq::Body>) -> Result<String, AiError> {
        let status = response.status().as_u16();
        let body = self.read_capped(response.into_body().into_reader())?;
        if !(200..300).contains(&status) {
            let excerpt: String = body.chars().take(512).collect();
            return Err(AiError::new(
                "AI_HTTP_STATUS",
                format!("provider returned HTTP {status}: {}", excerpt.trim()),
            ));
        }
        Ok(body)
    }

    fn read_capped(&self, reader: impl Read) -> Result<String, AiError> {
        let limit = self.config.max_response_bytes;
        let mut buf = Vec::new();
        reader
            .take((limit + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|e| AiError::new("AI_UNREACHABLE", format!("reading response: {e}")))?;
        if buf.len() > limit {
            return Err(AiError::new(
                "AI_RESPONSE_TOO_LARGE",
                format!("response exceeds the {limit} byte limit"),
            ));
        }
        String::from_utf8(buf)
            .map_err(|_| AiError::new("AI_RESPONSE_INVALID", "response is not valid UTF-8"))
    }

    /// Optional reachability/model probe: `GET /models`. Sends no
    /// project data. Returns warnings (e.g. model not listed).
    pub fn probe(&self) -> Result<Vec<String>, AiError> {
        let mut request = self.agent().get(&self.url("/models"));
        if let Some(key) = self.api_key()? {
            request = request.header("Authorization", &format!("Bearer {key}"));
        }
        let response = request.call().map_err(map_ureq_error)?;
        let body = self.read_response(response)?;
        let value: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| AiError::new("AI_RESPONSE_INVALID", format!("/models response: {e}")))?;
        let mut warnings = Vec::new();
        if let Some(models) = value.get("data").and_then(|d| d.as_array()) {
            let listed = models.iter().any(|m| {
                m.get("id").and_then(|id| id.as_str()) == Some(self.config.model.as_str())
            });
            if !listed {
                warnings.push(format!(
                    "model {:?} is not listed by the endpoint; it may still work, or the name may be wrong",
                    self.config.model
                ));
            }
        } else {
            warnings.push("endpoint /models response has no model list".into());
        }
        Ok(warnings)
    }
}

fn map_ureq_error(error: ureq::Error) -> AiError {
    // HTTP status is handled in `read_response`
    // (`http_status_as_error(false)`), so every ureq error here is
    // transport-level: DNS, connect, TLS, timeout or protocol.
    let message = error.to_string();
    if matches!(error, ureq::Error::Timeout(_))
        || message.to_lowercase().contains("timed out")
        || message.to_lowercase().contains("timeout")
    {
        AiError::new(
            "AI_TIMEOUT",
            format!("provider request timed out: {message}"),
        )
    } else {
        AiError::new("AI_UNREACHABLE", format!("provider unreachable: {message}"))
    }
}

impl AiProvider for OpenAiCompatibleProvider {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn capabilities(&self) -> AiCapabilities {
        let mut warnings = Vec::new();
        if self.config.kind == AiProviderKind::Local && self.config.endpoint.starts_with("http://")
        {
            warnings.push(
                "local endpoint uses plain http; keep it on loopback or a trusted network".into(),
            );
        }
        let key_source = self.config.key_source_with(self.store.as_ref());
        if (self.config.api_key_env.is_some() || self.config.credential_account.is_some())
            && key_source.is_none()
        {
            warnings.push(
                "no API key in the OS credential store or the named environment variable".into(),
            );
        }
        AiCapabilities {
            provider_id: self.config.id.clone(),
            kind: self.config.kind,
            endpoint: self.config.endpoint.clone(),
            model: self.config.model.clone(),
            streaming: false,
            structured_json: true,
            requires_consent: self.config.kind == AiProviderKind::Cloud,
            api_key_configured: key_source.is_some(),
            api_key_source: key_source.map(str::to_string),
            warnings,
        }
    }

    fn generate(&self, request: &AiRequest) -> Result<AiResponse, AiError> {
        // A health-check provider may carry no model; generation
        // must refuse before any network call.
        self.config.validate()?;
        request.validate()?;
        let mut body = serde_json::json!({
            "model": self.config.model,
            "messages": [
                { "role": "system", "content": redact(&request.system) },
                { "role": "user", "content": redact(&request.prompt) },
            ],
        });
        if let Some(max_tokens) = request.max_tokens {
            body["max_tokens"] = serde_json::json!(max_tokens);
        }
        if let Some(temperature) = request.temperature {
            body["temperature"] = serde_json::json!(temperature);
        }
        let mut http = self
            .agent()
            .post(&self.url("/chat/completions"))
            .header("Content-Type", "application/json");
        if let Some(key) = self.api_key()? {
            http = http.header("Authorization", &format!("Bearer {key}"));
        }
        let response = http.send_json(&body).map_err(map_ureq_error)?;
        let text = self.read_response(response)?;
        let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| {
            AiError::new(
                "AI_RESPONSE_INVALID",
                format!("provider response is not JSON: {e}"),
            )
        })?;
        let choice = value.get("choices").and_then(|c| c.get(0)).ok_or_else(|| {
            AiError::new("AI_RESPONSE_INVALID", "provider response has no choices")
        })?;
        let content = choice
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_str())
            .ok_or_else(|| {
                AiError::new(
                    "AI_RESPONSE_INVALID",
                    "provider response choice has no text content",
                )
            })?;
        Ok(AiResponse {
            provider_id: self.config.id.clone(),
            model: value
                .get("model")
                .and_then(|m| m.as_str())
                .unwrap_or(&self.config.model)
                .to_string(),
            content: content.to_string(),
            finish_reason: choice
                .get("finish_reason")
                .and_then(|f| f.as_str())
                .map(str::to_string),
        })
    }
}

/// Redact secrets and sensitive paths from text destined for a prompt,
/// a log or the UI. Conservative pattern removal without a regex
/// dependency: `sk-…` keys, bearer tokens, `key=value` secrets and
/// home-directory prefixes.
pub fn redact(text: &str) -> String {
    // One shared redaction implementation with export sanitization
    // (audit V3/V4): Bearer/Basic, assignments, URL userinfo, PEM,
    // MAC, home paths, token prefixes, JWTs and e-mails.
    crate::sanitize::sanitize_string(text).0
}

// --- Theme proposal workflow (guide section 13.2) ---

/// Exact request preview for the consent gate: what would be sent,
/// to whom. The UI shows this verbatim before any network call.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiRequestPreview {
    pub provider_id: String,
    pub kind: AiProviderKind,
    pub endpoint: String,
    pub model: String,
    pub system: String,
    pub prompt: String,
    pub sends_project_data: bool,
    pub requires_consent: bool,
    /// Hash of the exact (redacted) system+prompt+endpoint+model.
    /// Consent is bound to this hash (audit V3).
    pub request_hash: String,
}

pub fn request_hash(config: &AiProviderConfig, request: &AiRequest) -> String {
    crate::theme_engine::content_hash(&format!(
        "{}\n{}\n{}\n{}\n{}",
        config.endpoint,
        config.model,
        redact(&request.system),
        redact(&request.prompt),
        request.max_tokens.unwrap_or(0)
    ))
}

pub fn build_theme_request(
    brief: &str,
    current_tokens: Option<&ThemeTokens>,
) -> Result<AiRequest, AiError> {
    let brief = brief.trim();
    if brief.is_empty() {
        return Err(AiError::new(
            "AI_REQUEST_INVALID",
            "brief must not be empty",
        ));
    }
    if brief.len() > MAX_BRIEF_BYTES {
        return Err(AiError::new(
            "AI_REQUEST_INVALID",
            format!("brief exceeds {MAX_BRIEF_BYTES} bytes"),
        ));
    }
    let system = "You design desktop theme tokens for ScarLiX Studio. \
        Reply with a single JSON object only, no markdown fences, no commentary. \
        The object must match this shape: {\"schemaVersion\":\"1.0.0\",\
        \"colors\":{\"background\":\"#RRGGBB\",\"surface\":\"#RRGGBB\",\
        \"surfaceElevated\":\"#RRGGBB\",\"primary\":\"#RRGGBB\",\"secondary\":\"#RRGGBB\",\
        \"accent\":\"#RRGGBB\",\"text\":\"#RRGGBB\",\"textMuted\":\"#RRGGBB\",\
        \"border\":\"#RRGGBB\",\"success\":\"#RRGGBB\",\"warning\":\"#RRGGBB\",\
        \"danger\":\"#RRGGBB\"},\"typography\":{\"family\":\"Inter\",\"sizeBase\":14,\
        \"weightRegular\":400,\"weightMedium\":500,\"weightBold\":700},\
        \"shape\":{\"radiusSmall\":6,\"radiusMedium\":10,\"radiusLarge\":16,\"borderWidth\":1},\
        \"spacing\":{\"xs\":4,\"sm\":8,\"md\":12,\"lg\":16,\"xl\":24},\
        \"effects\":{\"panelOpacity\":0.94,\"blurIntent\":18}}. \
        All twelve colors are required, hex sRGB, text must contrast with background."
        .to_string();
    let mut prompt = format!("Theme brief: {}", brief);
    if let Some(tokens) = current_tokens {
        prompt.push_str(
            "\n\nCurrent theme tokens to revise (keep what fits, change what the brief asks):\n",
        );
        prompt.push_str(&canonical_tokens_json(tokens));
    }
    // Redact the whole prompt (brief + current tokens) here so the
    // preview is byte-identical to what generate sends (audit V3).
    let prompt = redact(&prompt);
    let request = AiRequest {
        system: redact(&system),
        prompt,
        max_tokens: Some(1200),
        temperature: Some(0.7),
    };
    request.validate()?;
    Ok(request)
}

pub fn preview_theme_request(
    config: &AiProviderConfig,
    brief: &str,
    current_tokens: Option<&ThemeTokens>,
) -> Result<AiRequestPreview, AiError> {
    config.validate()?;
    let request = build_theme_request(brief, current_tokens)?;
    let hash = request_hash(config, &request);
    Ok(AiRequestPreview {
        provider_id: config.id.clone(),
        kind: config.kind,
        endpoint: config.endpoint.clone(),
        model: config.model.clone(),
        system: request.system,
        prompt: request.prompt,
        sends_project_data: current_tokens.is_some(),
        requires_consent: true,
        request_hash: hash,
    })
}

/// A parsed, validated (or rejected) AI theme proposal. Applying it is
/// a separate explicit user action through the existing save flow.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeProposal {
    pub provider_id: String,
    pub model: String,
    pub valid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<ThemeTokens>,
    pub issues: Vec<ValidationError>,
    /// Per-token diff against the current tokens, when both exist.
    pub diff: Vec<TokenDiff>,
    /// Bounded, redacted excerpt of the raw model output for review.
    pub raw_excerpt: String,
}

pub fn proposal_from_response(
    response: &AiResponse,
    current_tokens: Option<&ThemeTokens>,
) -> ThemeProposal {
    let raw_excerpt: String = redact(&response.content).chars().take(2000).collect();
    let json_text = extract_json_object(&response.content);
    let (tokens, issues) = match json_text {
        None => (
            None,
            vec![ValidationError::new(
                "proposal",
                "model output contains no JSON object",
            )],
        ),
        Some(text) => match ThemeTokens::from_json(&text) {
            Ok(tokens) => {
                let issues = tokens.validate();
                (Some(tokens), issues)
            }
            Err(e) => (None, vec![e]),
        },
    };
    let valid = tokens.is_some() && issues.is_empty();
    let diff = match (&tokens, current_tokens) {
        (Some(new), Some(old)) if valid => diff_tokens(old, new),
        _ => Vec::new(),
    };
    ThemeProposal {
        provider_id: response.provider_id.clone(),
        model: response.model.clone(),
        valid,
        tokens: if valid { tokens } else { None },
        issues,
        diff,
        raw_excerpt,
    }
}

/// Extract the first balanced-looking JSON object, tolerating code
/// fences and surrounding commentary. The result is still fully
/// parsed and validated afterwards; this only locates the payload.
fn extract_json_object(content: &str) -> Option<String> {
    let start = content.find('{')?;
    let end = content.rfind('}')?;
    if end <= start {
        return None;
    }
    Some(content[start..=end].to_string())
}

/// Generate a theme proposal. `consent` must be true: the caller (UI)
/// has shown [`preview_theme_request`] output and the user confirmed
/// sending exactly that content to this provider.
pub fn generate_theme_proposal(
    provider: &dyn AiProvider,
    brief: &str,
    current_tokens: Option<&ThemeTokens>,
    consent: bool,
) -> Result<ThemeProposal, AiError> {
    generate_theme_proposal_consented(provider, None, brief, current_tokens, consent, None)
}

/// Consent bound to the preview hash: if brief, tokens, endpoint or
/// model changed after the preview, the hash differs and nothing is
/// sent (audit V3). The desktop shell always passes the hash.
pub fn generate_theme_proposal_consented(
    provider: &dyn AiProvider,
    config: Option<&AiProviderConfig>,
    brief: &str,
    current_tokens: Option<&ThemeTokens>,
    consent: bool,
    consent_hash: Option<&str>,
) -> Result<ThemeProposal, AiError> {
    if !consent {
        return Err(AiError::new(
            "AI_CONSENT_REQUIRED",
            "explicit consent is required before sending anything to an AI provider",
        ));
    }
    let request = build_theme_request(brief, current_tokens)?;
    if let Some(expected) = consent_hash {
        let config = config.ok_or_else(|| {
            AiError::new(
                "AI_CONSENT_REQUIRED",
                "consent hash given without provider config to verify it against",
            )
        })?;
        if request_hash(config, &request) != expected {
            return Err(AiError::new(
                "AI_CONSENT_STALE",
                "the request changed after the preview; preview again and re-consent",
            ));
        }
    }
    let response = provider.generate(&request)?;
    Ok(proposal_from_response(&response, current_tokens))
}

// --- Endpoint profiles and health check (point 4) ---

/// A named endpoint preset. Profiles carry no secret; cloud is
/// opt-in and only ever contacted after explicit consent.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiEndpointProfile {
    pub id: String,
    pub name: String,
    /// "local", "home-server" or "cloud".
    pub tier: String,
    pub config: AiProviderConfig,
    pub note: String,
}

#[allow(clippy::too_many_arguments)]
fn profile(
    id: &str,
    name: &str,
    tier: &str,
    kind: AiProviderKind,
    endpoint: &str,
    api_key_env: Option<&str>,
    credential_account: Option<&str>,
    note: &str,
) -> AiEndpointProfile {
    AiEndpointProfile {
        id: id.into(),
        name: name.into(),
        tier: tier.into(),
        config: AiProviderConfig {
            id: id.into(),
            kind,
            endpoint: endpoint.into(),
            model: String::new(),
            api_key_env: api_key_env.map(str::to_string),
            credential_account: credential_account.map(str::to_string),
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
        },
        note: note.into(),
    }
}

/// Built-in profiles: local llama.cpp / Ollama / LM Studio, a home
/// server on the LAN, and cloud opt-in. Model is left empty on
/// purpose; the health check lists what the endpoint offers.
pub fn endpoint_profiles() -> Vec<AiEndpointProfile> {
    vec![
        profile("local-llama-cpp", "llama.cpp (local)", "local", AiProviderKind::Local,
            "http://127.0.0.1:8080/v1", None, None,
            "llama-server --port 8080; no key needed on loopback"),
        profile("local-ollama", "Ollama (local)", "local", AiProviderKind::Local,
            "http://127.0.0.1:11434/v1", None, None,
            "Ollama OpenAI-compatible endpoint; no key needed"),
        profile("local-lm-studio", "LM Studio (local)", "local", AiProviderKind::Local,
            "http://127.0.0.1:1234/v1", None, None,
            "LM Studio local server; no key needed"),
        profile("home-server", "Home server (LAN)", "home-server", AiProviderKind::Local,
            "http://192.168.1.10:8080/v1", None, Some("home-server"),
            "Edit the address to your server; a key over plain http to a LAN host is refused, use https or no key on a trusted network"),
        profile("cloud-openai", "Cloud API (opt-in)", "cloud", AiProviderKind::Cloud,
            "https://api.openai.com/v1", Some("OPENAI_API_KEY"), Some("cloud-openai"),
            "Opt-in only; key from the OS credential store or OPENAI_API_KEY; every request needs consent"),
    ]
}

/// Health check result: reachability, offered models, latency.
/// Sends no project data; only `GET /models`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiHealth {
    pub provider_id: String,
    pub endpoint: String,
    pub reachable: bool,
    pub models: Vec<String>,
    pub configured_model_listed: bool,
    pub latency_ms: u64,
    pub api_key_source: Option<String>,
    pub warnings: Vec<String>,
}

impl OpenAiCompatibleProvider {
    pub fn health(&self) -> Result<AiHealth, AiError> {
        let started = std::time::Instant::now();
        let mut request = self.agent().get(&self.url("/models"));
        if let Some(key) = self.api_key()? {
            request = request.header("Authorization", &format!("Bearer {key}"));
        }
        let response = request.call().map_err(map_ureq_error)?;
        let body = self.read_response(response)?;
        let value: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| AiError::new("AI_RESPONSE_INVALID", format!("/models response: {e}")))?;
        let mut models: Vec<String> = value
            .get("data")
            .and_then(|d| d.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|m| m.get("id").and_then(|id| id.as_str()))
                    .take(256)
                    .map(|id| id.chars().take(128).collect())
                    .collect()
            })
            .unwrap_or_default();
        models.sort();
        models.dedup();
        let listed = models.iter().any(|m| m == &self.config.model);
        let mut warnings = Vec::new();
        if models.is_empty() {
            warnings.push("endpoint /models response has no model list".into());
        } else if !self.config.model.is_empty() && !listed {
            warnings.push(format!(
                "model {:?} is not listed by the endpoint; it may still work, or the name may be wrong",
                self.config.model
            ));
        }
        Ok(AiHealth {
            provider_id: self.config.id.clone(),
            endpoint: self.config.endpoint.clone(),
            reachable: true,
            models,
            configured_model_listed: listed,
            latency_ms: started.elapsed().as_millis() as u64,
            api_key_source: self
                .config
                .key_source_with(self.store.as_ref())
                .map(str::to_string),
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use std::net::TcpListener;
    use std::sync::mpsc;

    fn config(endpoint: &str) -> AiProviderConfig {
        AiProviderConfig {
            id: "local-test".into(),
            kind: AiProviderKind::Local,
            endpoint: endpoint.into(),
            model: "test-model".into(),
            api_key_env: None,
            credential_account: None,
            timeout_secs: 10,
            max_response_bytes: 64 * 1024,
        }
    }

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
                endpoint: "mock://local".into(),
                model: "mock-model".into(),
                streaming: false,
                structured_json: true,
                requires_consent: true,
                api_key_configured: false,
                api_key_source: None,
                warnings: Vec::new(),
            }
        }
        fn generate(&self, _request: &AiRequest) -> Result<AiResponse, AiError> {
            Ok(AiResponse {
                provider_id: "mock".into(),
                model: "mock-model".into(),
                content: self.content.clone(),
                finish_reason: Some("stop".into()),
            })
        }
    }

    #[test]
    fn config_validation_rules() {
        assert!(config("http://127.0.0.1:1234/v1").validate().is_ok());
        let mut cloud = config("http://api.example.com/v1");
        cloud.kind = AiProviderKind::Cloud;
        assert_eq!(cloud.validate().unwrap_err().code, "AI_CONFIG_INVALID");
        cloud.endpoint = "https://api.example.com/v1".into();
        assert!(cloud.validate().is_ok());

        let mut keyed = config("http://192.168.1.10:1234/v1");
        keyed.api_key_env = Some("MY_KEY".into());
        assert_eq!(keyed.validate().unwrap_err().code, "AI_INSECURE_ENDPOINT");

        let mut bad_env = config("http://127.0.0.1:1234/v1");
        bad_env.api_key_env = Some("not a var!".into());
        assert!(bad_env.validate().is_err());

        let mut userinfo = config("https://user:pass@api.example.com/v1");
        userinfo.kind = AiProviderKind::Cloud;
        assert!(userinfo.validate().is_err());
    }

    #[test]
    fn redaction_removes_secrets_and_home_paths() {
        let text = "key sk-1234567890abcdef at /home/morena/projects/x \
                    api_key=hunter2hunter2 Authorization: Bearer abcdefghij";
        let redacted = redact(text);
        assert!(!redacted.contains("sk-1234"), "{redacted}");
        assert!(!redacted.contains("morena"), "{redacted}");
        assert!(!redacted.contains("hunter2"), "{redacted}");
        assert!(redacted.contains("~/projects/x"), "{redacted}");
    }

    #[test]
    fn consent_is_required_before_generate() {
        let provider = MockProvider {
            content: "{}".into(),
        };
        let err = generate_theme_proposal(&provider, "dark forest", None, false).unwrap_err();
        assert_eq!(err.code, "AI_CONSENT_REQUIRED");
    }

    #[test]
    fn valid_proposal_parsed_validated_and_diffed() {
        let mut changed = tokens();
        changed.colors.insert("primary".into(), "#00FF00".into());
        let provider = MockProvider {
            content: format!(
                "Here you go:\n```json\n{}\n```",
                canonical_tokens_json(&changed)
            ),
        };
        let proposal =
            generate_theme_proposal(&provider, "greener", Some(&tokens()), true).unwrap();
        assert!(proposal.valid, "issues: {:?}", proposal.issues);
        assert_eq!(
            proposal.tokens.unwrap().colors.get("primary").unwrap(),
            "#00FF00"
        );
        assert!(proposal
            .diff
            .iter()
            .any(|d| d.path == "colors.primary" && d.change == "changed"));
    }

    #[test]
    fn invalid_proposal_is_reported_not_applied() {
        let provider = MockProvider {
            content: "{\"schemaVersion\":\"1.0.0\",\"colors\":{\"primary\":\"purple\"}}".into(),
        };
        let proposal = generate_theme_proposal(&provider, "x", Some(&tokens()), true).unwrap();
        assert!(!proposal.valid);
        assert!(proposal.tokens.is_none());
        assert!(!proposal.issues.is_empty());

        let provider = MockProvider {
            content: "no json here, sorry".into(),
        };
        let proposal = generate_theme_proposal(&provider, "x", None, true).unwrap();
        assert!(!proposal.valid);
        assert!(proposal.tokens.is_none());
    }

    #[test]
    fn preview_shows_exact_request_and_redacts_brief() {
        let preview = preview_theme_request(
            &config("http://127.0.0.1:1234/v1"),
            "dark, my key is sk-1234567890abcdef",
            Some(&tokens()),
        )
        .unwrap();
        assert!(preview.sends_project_data);
        assert!(preview.requires_consent);
        assert!(!preview.prompt.contains("sk-1234"));
        assert!(preview.prompt.contains("colors"));
    }

    /// Spin up a one-shot mock OpenAI-compatible server on loopback.
    /// Returns (endpoint, receiver for the raw request text).
    fn mock_server(status: u16, body: String) -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                // Read headers, then the body per Content-Length.
                let mut header_end = None;
                let mut content_length = 0usize;
                loop {
                    match stream.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&chunk[..n]);
                            if header_end.is_none() {
                                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                    header_end = Some(pos + 4);
                                    let headers =
                                        String::from_utf8_lossy(&buf[..pos]).to_lowercase();
                                    for line in headers.lines() {
                                        if let Some(v) = line.strip_prefix("content-length:") {
                                            content_length = v.trim().parse().unwrap_or(0);
                                        }
                                    }
                                }
                            }
                            if let Some(end) = header_end {
                                if buf.len() >= end + content_length {
                                    break;
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
                let _ = tx.send(String::from_utf8_lossy(&buf).into_owned());
                let response = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        (format!("http://{addr}/v1"), rx)
    }

    #[test]
    fn http_provider_round_trip_against_mock_server() {
        let body = serde_json::json!({
            "model": "test-model",
            "choices": [{
                "message": {"role": "assistant", "content": "{\"ok\":true}"},
                "finish_reason": "stop"
            }]
        })
        .to_string();
        let (endpoint, rx) = mock_server(200, body);
        std::env::set_var("SCARLIX_TEST_AI_KEY", "test-key-value");
        let mut cfg = config(&endpoint);
        cfg.api_key_env = Some("SCARLIX_TEST_AI_KEY".into());
        let provider = OpenAiCompatibleProvider::new(cfg).unwrap();
        let response = provider
            .generate(&AiRequest {
                system: "sys".into(),
                prompt: "hello".into(),
                max_tokens: Some(16),
                temperature: None,
            })
            .unwrap();
        assert_eq!(response.content, "{\"ok\":true}");
        let raw_request = rx.recv().unwrap();
        assert!(
            raw_request.contains("POST /v1/chat/completions"),
            "{raw_request}"
        );
        assert!(
            raw_request
                .to_lowercase()
                .contains("authorization: bearer test-key-value"),
            "{raw_request}"
        );
        // ureq 3 serializes JSON with spaces; parse the body
        // instead of matching one exact byte shape.
        let request_body = raw_request.split("\r\n\r\n").nth(1).unwrap_or("");
        let request_json: serde_json::Value = serde_json::from_str(request_body).unwrap();
        assert_eq!(request_json["model"], "test-model");
        std::env::remove_var("SCARLIX_TEST_AI_KEY");
    }

    #[test]
    fn http_provider_errors_are_structured() {
        let (endpoint, _rx) = mock_server(500, "{\"error\":\"boom\"}".into());
        let provider = OpenAiCompatibleProvider::new(config(&endpoint)).unwrap();
        let err = provider
            .generate(&AiRequest {
                system: "s".into(),
                prompt: "p".into(),
                max_tokens: None,
                temperature: None,
            })
            .unwrap_err();
        assert_eq!(err.code, "AI_HTTP_STATUS");
        assert!(err.message.contains("500"));

        // Oversized response is refused, not buffered unboundedly.
        let big = "x".repeat(5000);
        let (endpoint, _rx) = mock_server(200, big);
        let mut cfg = config(&endpoint);
        cfg.max_response_bytes = 1024;
        let provider = OpenAiCompatibleProvider::new(cfg).unwrap();
        let err = provider
            .generate(&AiRequest {
                system: "s".into(),
                prompt: "p".into(),
                max_tokens: None,
                temperature: None,
            })
            .unwrap_err();
        assert_eq!(err.code, "AI_RESPONSE_TOO_LARGE");
    }

    #[test]
    fn loopback_check_rejects_127_hostname() {
        let mut cfg = config("http://127.evil.example/v1");
        cfg.api_key_env = Some("MY_API_KEY".into());
        assert_eq!(cfg.validate().unwrap_err().code, "AI_INSECURE_ENDPOINT");
        for ok in [
            "http://127.0.0.2:1234/v1",
            "http://[::1]:1234/v1",
            "http://localhost:1234/v1",
        ] {
            let mut cfg = config(ok);
            cfg.api_key_env = Some("MY_API_KEY".into());
            assert!(cfg.validate().is_ok(), "{ok}");
        }
        // Env name must look like a secret name.
        let mut cfg = config("https://api.example.com/v1");
        cfg.api_key_env = Some("HOME".into());
        assert!(cfg.validate().is_err());
        assert!(!redact("Authorization: Bearer abcdef123456").contains("abcdef123456"));
    }

    #[test]
    fn consent_hash_binds_preview_content() {
        let cfg = config("http://127.0.0.1:1234/v1");
        let preview = preview_theme_request(&cfg, "calm blue", None).unwrap();
        let provider = MockProvider {
            content: "{}".into(),
        };
        let err = generate_theme_proposal_consented(
            &provider,
            Some(&cfg),
            "different brief",
            None,
            true,
            Some(&preview.request_hash),
        )
        .unwrap_err();
        assert_eq!(err.code, "AI_CONSENT_STALE");
    }

    #[test]
    fn missing_key_env_is_structured_error() {
        std::env::remove_var("SCARLIX_TEST_MISSING_KEY");
        let mut cfg = config("http://127.0.0.1:9/v1");
        cfg.api_key_env = Some("SCARLIX_TEST_MISSING_KEY".into());
        let provider = OpenAiCompatibleProvider::new(cfg).unwrap();
        assert!(!provider.capabilities().api_key_configured);
        let err = provider
            .generate(&AiRequest {
                system: "s".into(),
                prompt: "p".into(),
                max_tokens: None,
                temperature: None,
            })
            .unwrap_err();
        assert_eq!(err.code, "AI_API_KEY_MISSING");
    }

    #[test]
    fn endpoint_profiles_cover_local_home_and_cloud() {
        let profiles = endpoint_profiles();
        assert_eq!(profiles.len(), 5);
        let tiers: Vec<&str> = profiles.iter().map(|p| p.tier.as_str()).collect();
        assert!(tiers.contains(&"local"));
        assert!(tiers.contains(&"home-server"));
        assert!(tiers.contains(&"cloud"));
        for profile in &profiles {
            assert!(profile.config.model.is_empty());
            if profile.tier == "cloud" {
                assert!(profile.config.endpoint.starts_with("https://"));
                assert!(profile.config.credential_account.is_some());
            }
        }
    }

    #[test]
    fn health_check_lists_models_from_mock_server() {
        let body = serde_json::json!({
            "data": [{"id": "zeta-model"}, {"id": "test-model"}, {"id": "test-model"}]
        })
        .to_string();
        let (endpoint, rx) = mock_server(200, body);
        let provider = OpenAiCompatibleProvider::new(config(&endpoint)).unwrap();
        let health = provider.health().unwrap();
        assert!(health.reachable);
        assert_eq!(health.models, vec!["test-model", "zeta-model"]);
        assert!(health.configured_model_listed);
        assert!(health.warnings.is_empty());
        let raw = rx.recv().unwrap();
        assert!(raw.contains("GET /v1/models"), "{raw}");
    }

    #[test]
    fn health_check_works_without_a_model() {
        // Regression: the ai_health example (and the built-in
        // endpoint profiles) pass an empty model to discover what
        // the endpoint offers; that used to panic on
        // "model must not be empty" instead of listing models.
        let body = serde_json::json!({
            "data": [{"id": "only-model"}]
        })
        .to_string();
        let (endpoint, _rx) = mock_server(200, body);
        let mut cfg = config(&endpoint);
        cfg.model = String::new();
        // Full validation still requires a model for generation…
        assert_eq!(cfg.validate().unwrap_err().code, "AI_CONFIG_INVALID");
        // …but the health-check path accepts the empty model.
        let provider = OpenAiCompatibleProvider::for_health_check(cfg).unwrap();
        let health = provider.health().unwrap();
        assert!(health.reachable);
        assert_eq!(health.models, vec!["only-model"]);
        assert!(!health.configured_model_listed);
        assert!(health.warnings.is_empty());
        // Generation on a model-less provider is a structured
        // refusal, never a request with an empty model.
        let err = provider
            .generate(&AiRequest {
                system: "s".into(),
                prompt: "p".into(),
                max_tokens: None,
                temperature: None,
            })
            .unwrap_err();
        assert_eq!(err.code, "AI_CONFIG_INVALID");
        assert!(err.message.contains("model must not be empty"));
    }

    #[test]
    fn credential_account_counts_as_key_for_insecure_endpoint() {
        let mut cfg = config("http://192.168.1.10:8080/v1");
        cfg.credential_account = Some("home-server".into());
        assert_eq!(cfg.validate().unwrap_err().code, "AI_INSECURE_ENDPOINT");
        cfg.credential_account = Some("bad account".into());
        cfg.endpoint = "https://example.com/v1".into();
        assert!(cfg.validate().is_err());
    }
}
