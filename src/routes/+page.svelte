<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onDestroy, tick } from "svelte";
 
  async function openLink(url: string) {
    await invoke("open_url", { url });
  }
 
  let logs = $state<string[]>([]);
  let isRunning = $state(false);
  let activeButton = $state<"A" | "B" | null>(null);
  let logContainer = $state<HTMLDivElement | null>(null);
 
  let unlistenFn: (() => void) | null = null;
 
  async function startStream(button: "A" | "B") {
    if (isRunning) return;

    isRunning = true;
    activeButton = button;
    logs = [];

    if (unlistenFn) {
      unlistenFn();
      unlistenFn = null;
    }

    try {
      unlistenFn = await listen<string>("log-stream", async (event) => { 
        logs = [...logs, event.payload];
        await tick();  
        if (logContainer) {
          logContainer.scrollTop = logContainer.scrollHeight;
        }
      });

      const rustFn = button === "A" ? "activate_windows" : "activate_office";
      await invoke(rustFn);
    } catch (err) {
      const errorMsg = typeof err === "string" ? err : JSON.stringify(err);
      logs = [...logs, `[error] ${errorMsg}`];
    } finally {
      if (unlistenFn) {
        unlistenFn();
        unlistenFn = null;
      }
      isRunning = false;
      activeButton = null;
    }
  }
 
  function clearLogs() {
    logs = [];
  }
 
  onDestroy(() => {
    if (unlistenFn) unlistenFn();
  });
</script>
<link rel="stylesheet" href="/style.css">
<div class="shell">
  <!-- Background grid -->
  <div class="grid-bg" aria-hidden="true"></div>
 
  <!-- Header -->
  <header>
    <img src="/logo.png"  width="100" height="75" alt="logo">
    <h1>msacto</h1>
  </header>
 
  <!-- Action buttons -->
  <section class="actions" aria-label="Task controls">
    <button
      class="btn btn-primary"
      class:loading={activeButton === "A"}
      disabled={isRunning}
      onclick={() => startStream("A")}
      aria-busy={activeButton === "A"}
    >
      {#if activeButton === "A"}
        <span class="spinner" aria-hidden="true"></span>
        Activating Windows...
      {:else}
        <span class="btn-label">
          <span class="btn-key" aria-hidden="true">A</span>
          Activate Windows 10/11(HWID)
        </span>
      {/if}
    </button>
 
    <button
      class="btn btn-secondary"
      class:loading={activeButton === "B"}
      disabled={isRunning}
      onclick={() => startStream("B")}
      aria-busy={activeButton === "B"}
    >
      {#if activeButton === "B"}
        <span class="spinner" aria-hidden="true"></span>
        Activating Office...
      {:else}
        <span class="btn-label">
          <span class="btn-key" aria-hidden="true">B</span>
          Activate MS Office 2016-365(Ohook)
        </span>
      {/if}
    </button>
  </section>
 
  <!-- Log area -->
  <section class="log-section" aria-label="Log output">
    <div class="log-header">
      <div class="log-title">
        <span class="log-dot" class:active={isRunning} aria-hidden="true"></span>
        <span>Log</span>
        {#if logs.length > 0}
          <span class="log-count" aria-label="{logs.length} log entries">{logs.length}</span>
        {/if}
      </div>
      {#if logs.length > 0}
        <button class="btn-clear" onclick={clearLogs} aria-label="Clear logs">
          Clear
        </button>
      {/if}
    </div>
 
    <div
      class="log-area"
      bind:this={logContainer}
      role="log"
      aria-live="polite"
      aria-label="Streaming log output"
    >
      {#if logs.length === 0}
        <p class="log-empty">Press Activate Windows or Activate Office to start</p>
      {:else}
        {#each logs as line, i (i)}
          <div class="log-line" class:log-error={line.startsWith("[error]")}>
            <span class="log-idx" aria-hidden="true">{String(i + 1).padStart(3, "0")}</span>
            <span class="log-text">{line}</span>
          </div>
        {/each}
      {/if}
    </div>
  </section>
 
  <!-- Footer -->
  <footer>
    <span class="made-by">made by <strong>lvtik</strong></span>
    <div class="footer-links">
      <button
        class="link-btn"
        onclick={() => openLink("https://github.com/lvtik/msacto")}
        aria-label="GitHub">
        GitHub
      </button>
      <button
        class="link-btn"
        onclick={() => openLink("https://lvtik.github.io")}
        aria-label="Website">
        Website
      </button>
    </div>
  </footer>
</div>