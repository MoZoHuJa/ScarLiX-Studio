# AI Engine (Milestone F)

Optional AI assistance (guide section 13). No core workflow depends
on a provider: editing, validation, export and packaging all work
offline. Implementation: `crates/scarlix-core/src/ai.rs`, Tauri
commands `ai_list_providers`, `ai_validate_provider`,
`ai_preview_request`, `ai_generate_proposal`, UI in
`src/lib/AiAssistant.svelte`.

## Providers

One OpenAI-compatible chat-completions client serves both cases;
only configuration differs:

- **Local** (`kind: "local"`): a user-run inference server, e.g.
  `http://127.0.0.1:1234/v1`. Plain HTTP is allowed; sending an API
  key over plain HTTP to a non-loopback host is refused
  (`AI_INSECURE_ENDPOINT`).
- **Cloud** (`kind: "cloud"`): a hosted API, e.g.
  `https://api.openai.com/v1`. HTTPS is required.

Configuration is `endpoint`, `model`, `timeoutSecs` (1–300),
`maxResponseBytes` (1 KiB–4 MiB), optionally `apiKeyEnv` (the
**name** of an environment variable holding the API key) and
optionally `credentialAccount` (an account name in the OS
credential store). The credential store — Linux Secret Service
(GNOME Keyring / KWallet through libsecret's `secret-tool`) — is
the primary key source; the environment variable is the fallback.
The key is read at request time only, travels to `secret-tool`
over stdin, and is never stored in the project, the repository,
UI state or logs; the UI can set, delete and check existence of a
stored key but can never read it back.

Built-in endpoint profiles (`ai_endpoint_profiles`): llama.cpp
(`127.0.0.1:8080`), Ollama (`127.0.0.1:11434`) and LM Studio
(`127.0.0.1:1234`) locally, a home server on the LAN, and cloud
opt-in over HTTPS. The health check (`ai_health_check`) contacts
`GET /models`, lists the offered models with latency and sends no
project data. A key over plain HTTP to a non-loopback host is
refused regardless of its source.

Endpoint URLs with userinfo (`https://user:pass@host`) or fragments
are refused, so credentials cannot hide in a URL.

## Consent and redaction

Nothing is sent on its own. The flow is:

1. **Preview** (`ai_preview_request`): the backend returns the exact
   provider, endpoint, model, system message and user message that
   would be sent, including current draft tokens when a project is
   open. The UI shows this verbatim.
2. **Consent**: the user explicitly confirms sending exactly that
   content for that one request. Changing the configuration, brief
   or tokens invalidates the preview and the consent.
3. **Generate** (`ai_generate_proposal`): refuses without the
   consent flag (`AI_CONSENT_REQUIRED`). This applies to local
   endpoints too; for cloud it is a hard rule.
4. **Review**: the response is untrusted input. It is parsed and run
   through the existing theme validator; an invalid proposal is
   shown with issues and cannot be applied. A valid proposal shows
   palette and per-token diff, and applying it only changes the
   in-memory token draft — saving still goes through the normal
   explicit project save.

Briefs, prompts and error messages pass through redaction first:
`sk-…` keys, `api_key=`/`password=`/`token=` style values, bearer
tokens and home-directory prefixes (`/home/<user>/` → `~/`) are
removed. Redaction is conservative pattern removal, not a guarantee;
do not paste secrets into a brief.

`ai_validate_provider` with probing contacts `GET /models` on the
endpoint (no project data) and warns if the configured model is not
listed. Without probing it validates configuration only and sends
nothing.

## Limits

- Overall request timeout and a hard response-size cap; oversized
  responses are refused (`AI_RESPONSE_TOO_LARGE`), not buffered.
- Structured error codes: `AI_CONFIG_INVALID`,
  `AI_INSECURE_ENDPOINT`, `AI_API_KEY_MISSING`,
  `AI_CONSENT_REQUIRED`, `AI_REQUEST_INVALID`, `AI_UNREACHABLE`,
  `AI_TIMEOUT`, `AI_HTTP_STATUS`, `AI_RESPONSE_TOO_LARGE`,
  `AI_RESPONSE_INVALID`. Provider error bodies are excerpted
  (bounded, redacted), never echoed in full.
- No streaming, no tool calls, no automatic application, no
  execution of generated code. Theme proposals are the only
  workflow in this milestone.
- Tests run only against a mock provider and a loopback mock HTTP
  server; no real cloud calls are made in development or CI. A real
  endpoint (local server or cloud account) is unverified until the
  owner tries it.

## Agent interface (Milestone M3)

`crates/scarlix-core/src/ai_agent.rs` adds a machine-readable
discovery document and a fixed pipeline over the provider
abstraction above:

- **`agent-info`** (`ai_agent_info` command): operations
  (`theme.propose`, `theme.verify`, `theme.applyApproved`,
  `theme.export`), parameter bounds (brief ≤ 8 KiB, temperature
  0–1, maxTokens 256–2048, …), safety rules and validated export
  formats. `ai_agent_validate` refuses unknown operations,
  unknown parameters and out-of-bound values.
- **Verify**: candidate tokens pass the normal validator plus a
  text-on-background contrast floor of 4.5; below it the proposal
  is rejected however it was produced.
- **Diff**: per-token diff against the current theme, shown before
  any approval.
- **Approval**: bound to the exact proposal content hash. A
  changed proposal needs new approval; the core refuses a
  mismatched hash.
- **Apply**: returns the approved tokens to the normal project
  save flow. The agent module never writes files and never calls
  a provider; generation stays behind the consent gate, keys stay
  environment-only, and tests use mock providers only.
