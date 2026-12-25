<script lang="ts">
  import { onMount } from "svelte";
  import { safeColor, safeNumber, safeFontFamily } from "./cssSafe";
  import {
    aiAgentInfo,
    aiApplyApproved,
    aiGenerateProposal,
    aiPreviewRequest,
    aiValidateProvider,
    aiVerifyTokens,
  } from "./api";
  import type {
    AiCapabilities,
    AiProviderConfig,
    AiRequestPreview,
    CommandError,
    AgentInfo,
    ThemeProposal,
    ThemeTokens,
    VerifiedProposal,
  } from "./types";

  interface Props {
    /** Current draft tokens of the open project, if any. Sent to the
     * provider only as part of the previewed, consented request. */
    tokens: ThemeTokens | null;
    inDesktopShell: boolean;
    onApplyTokens: (tokens: ThemeTokens) => void;
  }
  let { tokens, inDesktopShell, onApplyTokens }: Props = $props();

  // Provider configuration holds no secret: only the name of the
  // environment variable that holds the key (guide section 13.3).
  let kind = $state<"local" | "cloud">("local");
  let endpoint = $state("http://127.0.0.1:1234/v1");
  let model = $state("");
  let apiKeyEnv = $state("");
  let timeoutSecs = $state(60);
  let brief = $state("");

  let capabilities = $state<AiCapabilities | null>(null);
  let preview = $state<AiRequestPreview | null>(null);
  let previewKey = $state("");
  let consent = $state(false);
  let proposal = $state<ThemeProposal | null>(null);
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");

  function config(): AiProviderConfig {
    return {
      id: kind === "local" ? "local" : "cloud",
      kind,
      endpoint: endpoint.trim(),
      model: model.trim(),
      apiKeyEnv: apiKeyEnv.trim() ? apiKeyEnv.trim() : undefined,
      timeoutSecs,
      maxResponseBytes: 1048576,
    };
  }

  // Any change to what would be sent invalidates preview + consent.
  const currentKey = $derived(
    JSON.stringify({ config: config(), brief, tokens }),
  );
  const previewCurrent = $derived(preview !== null && previewKey === currentKey);

  function errorMessage(e: unknown): string {
    if (e instanceof Error) return e.message;
    const err = e as Partial<CommandError>;
    if (err && typeof err.message === "string") {
      return err.code ? `[${err.code}] ${err.message}` : err.message;
    }
    return String(e);
  }

  function usePreset(next: "local" | "cloud") {
    kind = next;
    if (next === "local") {
      endpoint = "http://127.0.0.1:1234/v1";
      apiKeyEnv = "";
    } else {
      endpoint = "https://api.openai.com/v1";
      apiKeyEnv = "OPENAI_API_KEY";
    }
    capabilities = null;
  }

  async function run(action: () => Promise<void>) {
    busy = true;
    error = "";
    notice = "";
    try {
      await action();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  function validate(probe: boolean) {
    void run(async () => {
      capabilities = await aiValidateProvider(config(), probe);
      notice = probe
        ? "Provider endpoint contacted (no project data sent)."
        : "Provider configuration is valid. Nothing was sent.";
    });
  }

  function showPreview() {
    // Snapshot inputs before the await: an edit during the request
    // must not mark the returned preview as current.
    const snapshot = { config: config(), brief, tokens, key: currentKey };
    void run(async () => {
      preview = await aiPreviewRequest(snapshot.config, snapshot.brief, snapshot.tokens);
      previewKey = snapshot.key;
      consent = false;
      proposal = null;
    });
  }

  function generate() {
    if (!previewCurrent || !consent || !preview) return;
    const snapshot = {
      config: config(),
      brief,
      tokens,
      consentHash: preview.requestHash,
    };
    void run(async () => {
      proposal = await aiGenerateProposal(
        snapshot.config,
        snapshot.brief,
        snapshot.tokens,
        true,
        snapshot.consentHash,
      );
      consent = false;
      notice = proposal.valid
        ? "Proposal received and validated. Review it below; nothing was applied."
        : "Proposal received but failed validation. It cannot be applied.";
    });
  }

  // Verify -> diff -> approval -> apply (Milestone M3). Approval is
  // bound to the exact proposal hash; the core refuses a mismatch.
  let agentInfo = $state<AgentInfo | null>(null);
  let verified = $state<VerifiedProposal | null>(null);
  let approved = $state(false);
  onMount(async () => {
    if (!inDesktopShell) return;
    try {
      agentInfo = await aiAgentInfo();
    } catch {
      agentInfo = null;
    }
  });
  $effect(() => {
    const candidate = proposal?.valid ? proposal.tokens : null;
    approved = false;
    if (!candidate) {
      verified = null;
      return;
    }
    void aiVerifyTokens(candidate, tokens)
      .then((v) => (verified = v))
      .catch(() => (verified = null));
  });

  async function applyProposal() {
    if (!verified?.valid || !approved) return;
    busy = true;
    error = "";
    try {
      const applied = await aiApplyApproved(verified, {
        proposalHash: verified.proposalHash,
        approved: true,
      });
      onApplyTokens(applied);
      notice =
        "Approved proposal applied to the token draft. It is unsaved until you save the project.";
      proposal = null;
      preview = null;
      verified = null;
      approved = false;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }
</script>

<section aria-labelledby="ai-heading">
  <h2 id="ai-heading">AI Assistant</h2>
  <p class="muted">
    Optional theme proposals from a local or cloud OpenAI-compatible
    provider. Nothing is sent without showing you the exact request
    first and your explicit consent for that request. API keys are
    read from an environment variable only — never stored here or in
    the project. AI output is validated before it can be applied.
  </p>

  {#if error}
    <p class="status-error" role="alert">{error}</p>
  {/if}
  {#if notice}
    <p class="status-ok" aria-live="polite">{notice}</p>
  {/if}

  <fieldset>
    <legend>Provider</legend>
    <div class="preview-buttons" role="group" aria-label="Provider preset">
      <button
        type="button"
        aria-pressed={kind === "local"}
        onclick={() => usePreset("local")}
      >
        Local endpoint
      </button>
      <button
        type="button"
        aria-pressed={kind === "cloud"}
        onclick={() => usePreset("cloud")}
      >
        Cloud API
      </button>
    </div>
    <label>
      Endpoint (OpenAI-compatible base URL)
      <input bind:value={endpoint} autocomplete="off" spellcheck="false" />
    </label>
    <label>
      Model
      <input
        bind:value={model}
        required
        placeholder={kind === "local" ? "model name on your server" : "model name"}
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    <label>
      API key environment variable (name only, never the key)
      <input
        bind:value={apiKeyEnv}
        placeholder="OPENAI_API_KEY"
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    <label>
      Timeout (seconds)
      <input type="number" min="1" max="300" bind:value={timeoutSecs} />
    </label>
    <div class="preview-buttons">
      <button
        type="button"
        disabled={busy || !inDesktopShell || !model.trim()}
        onclick={() => validate(false)}
      >
        Validate configuration
      </button>
      <button
        type="button"
        disabled={busy || !inDesktopShell || !model.trim()}
        onclick={() => validate(true)}
      >
        {busy ? "Working…" : "Validate and contact endpoint (/models)"}
      </button>
    </div>
    {#if capabilities}
      <dl aria-label="Provider capabilities">
        <dt>Provider</dt>
        <dd>{capabilities.providerId} ({capabilities.kind})</dd>
        <dt>Endpoint / model</dt>
        <dd>{capabilities.endpoint} / {capabilities.model}</dd>
        <dt>API key</dt>
        <dd>{capabilities.apiKeyConfigured ? "configured in environment" : "not configured"}</dd>
        <dt>Consent</dt>
        <dd>required before every request</dd>
      </dl>
      {#each capabilities.warnings as warning (warning)}
        <p class="status-warning" role="note">{warning}</p>
      {/each}
    {/if}
  </fieldset>

  <fieldset>
    <legend>Theme proposal</legend>
    <label>
      Brief
      <textarea
        bind:value={brief}
        rows="3"
        placeholder="e.g. calm dark forest theme, muted greens, warm accent"
        aria-label="Theme brief"
      ></textarea>
    </label>
    <p class="muted">
      {tokens
        ? "The current draft tokens would be included so the model can revise them."
        : "No project tokens are open; only the brief would be sent."}
    </p>
    <button
      type="button"
      disabled={busy || !inDesktopShell || !model.trim() || !brief.trim()}
      onclick={showPreview}
    >
      Preview exact request
    </button>

    {#if preview && previewCurrent}
      <div aria-label="Request preview">
        <h3>Exact request — nothing sent yet</h3>
        <dl>
          <dt>To</dt>
          <dd>{preview.providerId} ({preview.kind}) at {preview.endpoint}</dd>
          <dt>Model</dt>
          <dd>{preview.model}</dd>
          <dt>Project data</dt>
          <dd>{preview.sendsProjectData ? "current draft tokens included below" : "none, brief only"}</dd>
        </dl>
        <label>
          System message
          <textarea readonly rows="6" value={preview.system} aria-label="System message"></textarea>
        </label>
        <label>
          User message
          <textarea readonly rows="10" value={preview.prompt} aria-label="User message"></textarea>
        </label>
        <label class="approve">
          <input type="checkbox" bind:checked={consent} />
          <span>
            I consent to sending exactly the content above to
            {preview.endpoint} for this one request.
          </span>
        </label>
        <button
          type="button"
          disabled={busy || !consent}
          onclick={generate}
        >
          {busy ? "Generating…" : "Send request and generate proposal"}
        </button>
      </div>
    {:else if preview}
      <p class="status-warning" role="note">
        Configuration, brief or tokens changed since the preview.
        Preview the exact request again before sending.
      </p>
    {/if}

    {#if proposal}
      <div aria-label="Proposal review">
        <h3>
          Proposal from {proposal.providerId} / {proposal.model} —
          {proposal.valid ? "valid" : "invalid"}
        </h3>
        {#if !proposal.valid}
          <p class="status-error" role="alert">
            This proposal failed validation and cannot be applied:
          </p>
          <ul>
            {#each proposal.issues as issue (issue.path + issue.message)}
              <li><code>{issue.path}</code>: {issue.message}</li>
            {/each}
          </ul>
        {:else if proposal.tokens}
          <ul class="palette" aria-label="Proposed color palette">
            {#each Object.entries(proposal.tokens.colors) as [name, hex] (name)}
              <li class="swatch">
                <div
                  class="swatch-color"
                  style="background-color: {safeColor(hex)}"
                  role="img"
                  aria-label="{name} color {hex}"
                ></div>
                <div class="swatch-label">{name} <code>{hex}</code></div>
              </li>
            {/each}
          </ul>
          {#if proposal.diff.length > 0}
            <h4>Changes vs current draft</h4>
            <ul aria-label="Token diff">
              {#each proposal.diff as diff (diff.path)}
                <li>
                  <code>{diff.path}</code>: {diff.change}
                  {#if diff.oldValue}<code>{diff.oldValue}</code> →{/if}
                  {#if diff.newValue}<code>{diff.newValue}</code>{/if}
                </li>
              {/each}
            </ul>
          {:else}
            <p class="muted">No token changes vs the current draft.</p>
          {/if}
          {#if verified}
            {#if verified.valid}
              <p>
                Verified (schema, roles, text contrast ≥ 4.5). Proposal hash
                <code>{verified.proposalHash.slice(0, 16)}…</code>
              </p>
              <label>
                <input type="checkbox" bind:checked={approved} />
                I approve applying exactly this proposal
              </label>
            {:else}
              <p class="status-error" role="alert">
                Verification failed:
                {verified.issues.map((i) => `${i.path}: ${i.message}`).join("; ")}
              </p>
            {/if}
          {/if}
          <button
            type="button"
            disabled={busy || !tokens || !verified?.valid || !approved}
            onclick={applyProposal}
          >
            Apply approved proposal to token draft
          </button>
          {#if !tokens}
            <p class="muted">Open a project first to apply a proposal.</p>
          {/if}
        {/if}
        <details>
          <summary>Raw model output (redacted excerpt)</summary>
          <pre>{proposal.rawExcerpt}</pre>
        </details>
      </div>
    {/if}
  </fieldset>

  {#if agentInfo}
    <details>
      <summary>Agent interface (agent-info discovery)</summary>
      <p class="muted">
        {agentInfo.format} {agentInfo.formatVersion} · Studio {agentInfo.studioVersion}
        · exports: {agentInfo.exportFormats.join(", ")}
      </p>
      <ul>
        {#each agentInfo.operations as op (op.id)}
          <li>
            <code>{op.id}</code> — {op.description}
            <span class="muted">
              ({op.mutating ? "mutating" : "read-only"}{op.requiresApproval
                ? ", approval required"
                : ""}; bounds:
              {op.parameters
                .map(
                  (param) =>
                    `${param.name}${param.required ? "*" : ""}` +
                    (param.min !== undefined || param.max !== undefined
                      ? ` [${param.min ?? "−∞"}..${param.max ?? "∞"}]`
                      : "") +
                    (param.maxLength ? ` ≤${param.maxLength}B` : ""),
                )
                .join(", ")})
            </span>
          </li>
        {/each}
      </ul>
      <ul class="muted">
        {#each agentInfo.safetyRules as rule}<li>{rule}</li>{/each}
      </ul>
    </details>
  {/if}
</section>
