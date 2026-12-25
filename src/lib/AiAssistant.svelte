<script lang="ts">
  import { t } from "./i18n";
  import { onMount } from "svelte";
  import { safeColor, safeNumber, safeFontFamily } from "./cssSafe";
  import {
    aiAgentInfo,
    aiApplyApproved,
    aiCredentialDelete,
    aiCredentialSet,
    aiCredentialStatus,
    aiEndpointProfiles,
    aiHealthCheck,
    aiGenerateProposal,
    aiPreviewRequest,
    aiValidateProvider,
    aiVerifyTokens,
  } from "./api";
  import type {
    AiCapabilities,
    AiCredentialStatus,
    AiEndpointProfile,
    AiHealth,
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
  let credentialAccount = $state("");
  let profiles = $state<AiEndpointProfile[]>([]);
  let profileId = $state("");
  let health = $state<AiHealth | null>(null);
  let credentialStatus = $state<AiCredentialStatus | null>(null);
  let keyInput = $state("");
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
      credentialAccount: credentialAccount.trim()
        ? credentialAccount.trim()
        : undefined,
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

  function useProfile(profile: AiEndpointProfile) {
    profileId = profile.id;
    kind = profile.config.kind;
    endpoint = profile.config.endpoint;
    apiKeyEnv = profile.config.apiKeyEnv ?? "";
    credentialAccount = profile.config.credentialAccount ?? "";
    health = null;
    capabilities = null;
    void refreshCredential();
  }

  async function refreshCredential() {
    if (!inDesktopShell || !credentialAccount.trim()) {
      credentialStatus = null;
      return;
    }
    try {
      credentialStatus = await aiCredentialStatus(credentialAccount.trim());
    } catch {
      credentialStatus = null;
    }
  }

  function healthCheck() {
    void run(async () => {
      health = await aiHealthCheck(config());
      notice = $t("ai.healthOk", {
        ms: health.latencyMs,
        count: health.models.length,
      });
    });
  }

  function storeKey() {
    if (!keyInput || !credentialAccount.trim()) return;
    void run(async () => {
      credentialStatus = await aiCredentialSet(
        credentialAccount.trim(),
        keyInput,
      );
      keyInput = "";
    });
  }

  function deleteKey() {
    void run(async () => {
      credentialStatus = await aiCredentialDelete(credentialAccount.trim());
    });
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
        ? $t("ai.endpointContacted")
        : $t("ai.configValid");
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
        ? $t("ai.proposalReceivedValid")
        : $t("ai.proposalReceivedInvalid");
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
      profiles = await aiEndpointProfiles();
    } catch {
      profiles = [];
    }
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
        $t("ai.approvedApplied");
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
  <h2 id="ai-heading">{$t("ai.title")}</h2>
  <p class="muted">
    {$t("ai.intro")}
  </p>

  {#if error}
    <p class="status-error" role="alert">{error}</p>
  {/if}
  {#if notice}
    <p class="status-ok" aria-live="polite">{notice}</p>
  {/if}

  <fieldset>
    <legend>{$t("ai.provider")}</legend>
    <div class="preview-buttons" role="group" aria-label={$t("ai.providerPreset")}>
      <button
        type="button"
        aria-pressed={kind === "local"}
        onclick={() => usePreset("local")}
      >
        {$t("ai.localEndpoint")}
      </button>
      <button
        type="button"
        aria-pressed={kind === "cloud"}
        onclick={() => usePreset("cloud")}
      >
        {$t("ai.cloudApi")}
      </button>
    </div>
    {#if profiles.length > 0}
      <label>
        {$t("ai.profile")}
        <select
          value={profileId}
          onchange={(e) => {
            const profile = profiles.find(
              (p) => p.id === (e.currentTarget as HTMLSelectElement).value,
            );
            if (profile) useProfile(profile);
          }}
        >
          <option value="">—</option>
          {#each profiles as profile (profile.id)}
            <option value={profile.id}>{profile.name}</option>
          {/each}
        </select>
      </label>
      {#each profiles as profile (profile.id)}
        {#if profile.id === profileId}
          <p class="muted">{profile.note}</p>
        {/if}
      {/each}
    {/if}
    <label>
      {$t("ai.endpointLabel")}
      <input bind:value={endpoint} autocomplete="off" spellcheck="false" />
    </label>
    <label>
      {$t("ai.model")}
      <input
        bind:value={model}
        required
        placeholder={kind === "local" ? $t("ai.modelNameServer") : $t("ai.modelName")}
        autocomplete="off"
        spellcheck="false"
        list="ai-models"
      />
    </label>
    {#if health && health.models.length > 0}
      <datalist id="ai-models">
        {#each health.models as offered (offered)}
          <option value={offered}></option>
        {/each}
      </datalist>
      <p class="muted">
        {$t("ai.modelsOffered")}: {health.models.join(", ")}
      </p>
    {/if}
    <label>
      {$t("ai.apiKeyEnvLabel")}
      <input
        bind:value={apiKeyEnv}
        placeholder="OPENAI_API_KEY"
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    <label>
      {$t("ai.credentialAccount")}
      <input
        bind:value={credentialAccount}
        placeholder="cloud-openai"
        autocomplete="off"
        spellcheck="false"
        onchange={() => void refreshCredential()}
      />
    </label>
    {#if credentialAccount.trim()}
      <label>
        {$t("ai.keyringKey")}
        <input
          type="password"
          bind:value={keyInput}
          placeholder={$t("ai.keyringPlaceholder")}
          autocomplete="off"
        />
      </label>
      <div class="preview-buttons">
        <button
          type="button"
          disabled={busy || !inDesktopShell || !keyInput}
          onclick={storeKey}
        >
          {$t("ai.keyringSet")}
        </button>
        <button
          type="button"
          disabled={busy || !inDesktopShell || !credentialStatus?.keyPresent}
          onclick={deleteKey}
        >
          {$t("ai.keyringDelete")}
        </button>
      </div>
      {#if credentialStatus}
        <p class="muted">
          {!credentialStatus.storeAvailable
            ? $t("ai.keyringUnavailable")
            : credentialStatus.keyPresent
              ? $t("ai.keyringPresent")
              : $t("ai.keyringAbsent")}
        </p>
      {/if}
    {/if}
    <label>
      {$t("ai.timeout")}
      <input type="number" min="1" max="300" bind:value={timeoutSecs} />
    </label>
    <div class="preview-buttons">
      <button
        type="button"
        disabled={busy || !inDesktopShell || !model.trim()}
        onclick={() => validate(false)}
      >
        {$t("ai.validateConfig")}
      </button>
      <button
        type="button"
        disabled={busy || !inDesktopShell || !model.trim()}
        onclick={() => validate(true)}
      >
        {busy ? $t("common.working") : $t("ai.validateAndContact")}
      </button>
      <button
        type="button"
        disabled={busy || !inDesktopShell}
        onclick={healthCheck}
      >
        {$t("ai.healthCheck")}
      </button>
    </div>
    {#if health}
      {#each health.warnings as warning (warning)}
        <p class="status-warning" role="note">{warning}</p>
      {/each}
    {/if}
    {#if capabilities}
      <dl aria-label={$t("ai.providerCapabilities")}>
        <dt>{$t("ai.provider")}</dt>
        <dd>{capabilities.providerId} ({capabilities.kind})</dd>
        <dt>{$t("ai.endpointModel")}</dt>
        <dd>{capabilities.endpoint} / {capabilities.model}</dd>
        <dt>{$t("ai.apiKey")}</dt>
        <dd>{capabilities.apiKeyConfigured ? $t("ai.keyConfigured") : $t("ai.keyNotConfigured")}</dd>
        <dt>{$t("ai.consent")}</dt>
        <dd>{$t("ai.consentRequired")}</dd>
      </dl>
      {#each capabilities.warnings as warning (warning)}
        <p class="status-warning" role="note">{warning}</p>
      {/each}
    {/if}
  </fieldset>

  <fieldset>
    <legend>{$t("ai.themeProposal")}</legend>
    <label>
      {$t("ai.brief")}
      <textarea
        bind:value={brief}
        rows="3"
        placeholder={$t("ai.briefPlaceholder")}
        aria-label={$t("ai.themeBrief")}
      ></textarea>
    </label>
    <p class="muted">
      {tokens
        ? $t("ai.tokensIncluded")
        : $t("ai.noTokensOpen")}
    </p>
    <button
      type="button"
      disabled={busy || !inDesktopShell || !model.trim() || !brief.trim()}
      onclick={showPreview}
    >
      {$t("ai.previewRequest")}
    </button>

    {#if preview && previewCurrent}
      <div aria-label={$t("ai.requestPreview")}>
        <h3>{$t("ai.exactRequest")}</h3>
        <dl>
          <dt>{$t("ai.to")}</dt>
          <dd>{preview.providerId} ({preview.kind}) at {preview.endpoint}</dd>
          <dt>{$t("ai.model")}</dt>
          <dd>{preview.model}</dd>
          <dt>{$t("ai.projectData")}</dt>
          <dd>{preview.sendsProjectData ? $t("ai.currentTokensBelow") : $t("ai.noneBriefOnly")}</dd>
        </dl>
        <label>
          {$t("ai.systemMessage")}
          <textarea readonly rows="6" value={preview.system} aria-label={$t("ai.systemMessage")}></textarea>
        </label>
        <label>
          {$t("ai.userMessage")}
          <textarea readonly rows="10" value={preview.prompt} aria-label={$t("ai.userMessage")}></textarea>
        </label>
        <label class="approve">
          <input type="checkbox" bind:checked={consent} />
          <span>
            {$t("ai.consentText", { endpoint: preview.endpoint })}
          </span>
        </label>
        <button
          type="button"
          disabled={busy || !consent}
          onclick={generate}
        >
          {busy ? $t("palette.generating") : $t("ai.sendAndGenerate")}
        </button>
      </div>
    {:else if preview}
      <p class="status-warning" role="note">
        {$t("ai.previewStale")}
      </p>
    {/if}

    {#if proposal}
      <div aria-label={$t("ai.proposalReview")}>
        <h3>
          {$t("ai.proposalFrom", {
            provider: proposal.providerId,
            model: proposal.model,
            validity: proposal.valid ? $t("common.valid") : $t("common.invalid"),
          })}
        </h3>
        {#if !proposal.valid}
          <p class="status-error" role="alert">
            {$t("ai.proposalInvalid")}
          </p>
          <ul>
            {#each proposal.issues as issue (issue.path + issue.message)}
              <li><code>{issue.path}</code>: {issue.message}</li>
            {/each}
          </ul>
        {:else if proposal.tokens}
          <ul class="palette" aria-label={$t("ai.proposedPalette")}>
            {#each Object.entries(proposal.tokens.colors) as [name, hex] (name)}
              <li class="swatch">
                <div
                  class="swatch-color"
                  style="background-color: {safeColor(hex)}"
                  role="img"
                  aria-label={$t("common.colorLabel", { name, hex })}
                ></div>
                <div class="swatch-label">{name} <code>{hex}</code></div>
              </li>
            {/each}
          </ul>
          {#if proposal.diff.length > 0}
            <h4>{$t("ai.changesVsDraft")}</h4>
            <ul aria-label={$t("ai.tokenDiff")}>
              {#each proposal.diff as diff (diff.path)}
                <li>
                  <code>{diff.path}</code>: {diff.change}
                  {#if diff.oldValue}<code>{diff.oldValue}</code> →{/if}
                  {#if diff.newValue}<code>{diff.newValue}</code>{/if}
                </li>
              {/each}
            </ul>
          {:else}
            <p class="muted">{$t("ai.noTokenChanges")}</p>
          {/if}
          {#if verified}
            {#if verified.valid}
              <p>
                {$t("ai.verifiedHash", { hash: verified.proposalHash.slice(0, 16) })}
              </p>
              <label>
                <input type="checkbox" bind:checked={approved} />
                {$t("ai.approveProposal")}
              </label>
            {:else}
              <p class="status-error" role="alert">
                {$t("ai.verificationFailed", {
                  issues: verified.issues
                    .map((i) => `${i.path}: ${i.message}`)
                    .join("; "),
                })}
              </p>
            {/if}
          {/if}
          <button
            type="button"
            disabled={busy || !tokens || !verified?.valid || !approved}
            onclick={applyProposal}
          >
            {$t("ai.applyProposal")}
          </button>
          {#if !tokens}
            <p class="muted">{$t("ai.openProjectFirst")}</p>
          {/if}
        {/if}
        <details>
          <summary>{$t("ai.rawOutput")}</summary>
          <pre>{proposal.rawExcerpt}</pre>
        </details>
      </div>
    {/if}
  </fieldset>

  {#if agentInfo}
    <details>
      <summary>{$t("ai.agentInterface")}</summary>
      <p class="muted">
        {$t("ai.agentInfoLine", {
          format: agentInfo.format,
          formatVersion: agentInfo.formatVersion,
          studioVersion: agentInfo.studioVersion,
          exports: agentInfo.exportFormats.join(", "),
        })}
      </p>
      <ul>
        {#each agentInfo.operations as op (op.id)}
          <li>
            <code>{op.id}</code> — {op.description}
            <span class="muted">
              ({op.mutating ? $t("ai.mutating") : $t("ai.readOnly")}{op.requiresApproval
                ? $t("ai.approvalRequiredSuffix")
                : ""}{$t("ai.boundsSuffix", { bounds: op.parameters
                .map(
                  (param) =>
                    `${param.name}${param.required ? "*" : ""}` +
                    (param.min !== undefined || param.max !== undefined
                      ? ` [${param.min ?? "−∞"}..${param.max ?? "∞"}]`
                      : "") +
                    (param.maxLength ? ` ≤${param.maxLength}B` : ""),
                )
                .join(", ") })}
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
