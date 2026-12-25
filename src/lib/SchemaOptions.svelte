<script lang="ts">
  import { t } from "./i18n";
  import { adapterOptionsPreview } from "./api";
  import type { OptionField, OptionSchema, OptionsPreview } from "./types";

  interface Props {
    schema: OptionSchema;
    values: Record<string, unknown>;
    inDesktopShell: boolean;
  }
  let { schema, values = $bindable(), inDesktopShell }: Props = $props();

  let search = $state("");
  let changedOnly = $state(false);
  let preview = $state<OptionsPreview | null>(null);
  let previewError = $state("");

  function isChanged(field: OptionField): boolean {
    const value = values[field.path] ?? field.default;
    return JSON.stringify(value) !== JSON.stringify(field.default);
  }

  const visibleFields = $derived(
    schema.fields.filter((field) => {
      if (changedOnly && !isChanged(field)) return false;
      const q = search.trim().toLowerCase();
      if (!q) return true;
      return (
        field.label.toLowerCase().includes(q) ||
        field.path.toLowerCase().includes(q) ||
        field.description.toLowerCase().includes(q) ||
        field.group.toLowerCase().includes(q)
      );
    }),
  );
  const groups = $derived([...new Set(visibleFields.map((f) => f.group))]);
  const changedCount = $derived(schema.fields.filter(isChanged).length);

  function setValue(path: string, value: unknown) {
    values = { ...values, [path]: value };
  }

  function resetAll() {
    values = {};
  }

  function display(value: unknown): string {
    return typeof value === "string" ? value : JSON.stringify(value);
  }

  // Try-before-save: the backend validates and renders; nothing is
  // written until the user plans/applies an export with these values.
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const snapshot = JSON.stringify(values);
    if (!inDesktopShell) return;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      try {
        preview = await adapterOptionsPreview(
          schema.adapterId,
          JSON.parse(snapshot) as Record<string, unknown>,
        );
        previewError = "";
      } catch (e) {
        preview = null;
        previewError = e instanceof Error ? e.message : String(e);
      }
    }, 300);
    return () => clearTimeout(timer);
  });
</script>

<div class="schema-options">
  <div class="schema-toolbar">
    <input
      type="search"
      bind:value={search}
      placeholder={$t("options.searchPlaceholder")}
      aria-label={$t("options.search")}
    />
    <label class="toggle-label">
      <input type="checkbox" bind:checked={changedOnly} />
      {$t("options.changedOnly", { count: changedCount })}
    </label>
    <button type="button" onclick={resetAll} disabled={changedCount === 0}>
      {$t("options.resetDefaults")}
    </button>
  </div>

  {#if visibleFields.length === 0}
    <p class="muted">{$t("options.noMatch")}</p>
  {/if}

  {#each groups as group (group)}
    <fieldset>
      <legend>{group}</legend>
      <div class="option-grid">
        {#each visibleFields.filter((f) => f.group === group) as field (field.path)}
          <div class={["option-field", isChanged(field) && "changed"]}>
            <label for="opt-{field.path}">
              {field.label}{field.required ? " *" : ""}
              {#if isChanged(field)}<span class="changed-dot" aria-label={$t("options.changed")}>●</span>{/if}
              <code>{field.path}</code>
            </label>
            {#if field.description}
              <p class="muted option-description">{field.description}</p>
            {/if}
            {#if field.kind === "boolean"}
              <label class="toggle-label">
                <input
                  id="opt-{field.path}"
                  type="checkbox"
                  checked={Boolean(values[field.path] ?? field.default)}
                  onchange={(e) => setValue(field.path, e.currentTarget.checked)}
                />
                {values[field.path] ?? field.default ? $t("common.on") : $t("common.off")}
              </label>
            {:else if field.kind === "choice"}
              <select
                id="opt-{field.path}"
                value={String(values[field.path] ?? field.default)}
                onchange={(e) => setValue(field.path, e.currentTarget.value)}
              >
                {#each field.choices ?? [] as choice (choice.value)}
                  <option value={choice.value}>{choice.label}</option>
                {/each}
              </select>
            {:else if field.kind === "number" || field.kind === "integer"}
              <input
                id="opt-{field.path}"
                type="number"
                min={field.min}
                max={field.max}
                step={field.step ?? (field.kind === "integer" ? 1 : "any")}
                value={Number(values[field.path] ?? field.default)}
                oninput={(e) =>
                  setValue(
                    field.path,
                    e.currentTarget.value === ""
                      ? field.default
                      : Number(e.currentTarget.value),
                  )}
              />
            {:else if field.kind === "color"}
              <div class="color-inputs">
                <input
                  id="opt-{field.path}"
                  type="color"
                  value={String(values[field.path] ?? field.default).slice(0, 7)}
                  aria-label={$t("common.colorPickerLabel", { label: field.label })}
                  oninput={(e) => setValue(field.path, e.currentTarget.value)}
                />
                <input
                  type="text"
                  value={String(values[field.path] ?? field.default)}
                  aria-label={$t("common.hexValueLabel", { label: field.label })}
                  autocomplete="off"
                  spellcheck="false"
                  oninput={(e) => setValue(field.path, e.currentTarget.value)}
                />
              </div>
            {:else}
              <input
                id="opt-{field.path}"
                type="text"
                value={String(values[field.path] ?? field.default)}
                autocomplete="off"
                spellcheck="false"
                oninput={(e) => setValue(field.path, e.currentTarget.value)}
              />
            {/if}
            {#if isChanged(field)}
              <p class="muted option-diff">
                {$t("options.defaultDiff", { from: display(field.default), to: display(values[field.path]) })}
              </p>
            {/if}
            {#each preview?.errors.filter((e) => e.path === field.path) ?? [] as issue (issue.message)}
              <p class="field-error" role="alert">{issue.message}</p>
            {/each}
          </div>
        {/each}
      </div>
    </fieldset>
  {/each}

  {#if previewError}
    <p class="status-error" role="alert">{$t("options.previewUnavailable", { message: previewError })}</p>
  {:else if preview}
    {#if preview.valid}
      <p class="status-ok" aria-live="polite">
        {$t("options.valid")}{preview.changed.length
          ? $t("options.changedFromDefaults", { count: preview.changed.length })
          : $t("options.allDefaults")}.
      </p>
    {:else}
      <p class="status-error" role="alert">
        {$t("options.issues", { count: preview.errors.length })}
      </p>
    {/if}
    <details>
      <summary>{$t("options.renderedPreview")}</summary>
      <pre>{preview.rendered}</pre>
    </details>
  {/if}
</div>
