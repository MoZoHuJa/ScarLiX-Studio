<script lang="ts">
  import { onDestroy, onMount } from "svelte";

  /**
   * Monaco editor, lazy-loaded: this component is only imported
   * (dynamically) by Widget/Plugin Studio, and monaco-editor itself
   * is dynamic-imported on mount, so neither Monaco nor its workers
   * are in the initial application bundle (guide section 3.1).
   * If Monaco fails to load, a plain textarea keeps editing usable.
   */
  let {
    value = $bindable(""),
    language = "json",
    ariaLabel = "Code editor",
    onchange,
  }: {
    value?: string;
    language?: string;
    ariaLabel?: string;
    onchange?: (value: string) => void;
  } = $props();

  let host: HTMLDivElement | undefined = $state();
  let loadError = $state("");
  let editor: {
    dispose(): void;
    getValue(): string;
    setValue(v: string): void;
    getModel(): { dispose(): void } | null;
  } | null = null;
  let applyingExternal = false;
  let destroyed = false;

  onMount(async () => {
    try {
      const [monaco, workerModule] = await Promise.all([
        import("monaco-editor/esm/vs/editor/editor.api"),
        import("monaco-editor/esm/vs/editor/editor.worker?worker"),
      ]);
      const EditorWorker = workerModule.default;
      (self as unknown as { MonacoEnvironment: unknown }).MonacoEnvironment = {
        getWorker: () => new EditorWorker(),
      };
      // JSON language support (syntax highlighting + basic diagnostics).
      await import("monaco-editor/esm/vs/language/json/monaco.contribution");
      if (!host || destroyed) return;
      const created = monaco.editor.create(host, {
        value,
        language,
        automaticLayout: true,
        minimap: { enabled: false },
        fontSize: 13,
        scrollBeyondLastLine: false,
        ariaLabel,
      });
      editor = created;
      created.onDidChangeModelContent(() => {
        if (applyingExternal) return;
        value = created.getValue();
        onchange?.(value);
      });
    } catch (e) {
      loadError = e instanceof Error ? e.message : String(e);
    }
  });

  // Keep the editor in sync when the parent replaces the document
  // (e.g. loading the sample), without echoing our own edits.
  $effect(() => {
    if (editor && editor.getValue() !== value) {
      applyingExternal = true;
      editor.setValue(value);
      applyingExternal = false;
    }
  });

  onDestroy(() => {
    destroyed = true;
    editor?.getModel()?.dispose();
    editor?.dispose();
    editor = null;
  });
</script>

{#if loadError}
  <p class="status-warning" role="note">
    Monaco failed to load ({loadError}); using a plain text editor instead.
  </p>
  <textarea
    aria-label={ariaLabel}
    rows="18"
    bind:value
    oninput={() => onchange?.(value)}
  ></textarea>
{:else}
  <div
    bind:this={host}
    class="monaco-host"
    role="textbox"
    aria-label={ariaLabel}
    aria-multiline="true"
  ></div>
{/if}

<style>
  .monaco-host {
    height: 22rem;
    border: 1px solid var(--border, #343c50);
    border-radius: 8px;
    overflow: hidden;
  }
  textarea {
    width: 100%;
    font-family: monospace;
  }
</style>
