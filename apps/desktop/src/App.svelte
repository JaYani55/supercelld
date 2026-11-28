<script>
  import Cells from "./lib/Cells.svelte";
  import Reader from "./lib/Reader.svelte";
  import Query from "./lib/Query.svelte";
  import { api } from "./api.js";
  import { selectedCell } from "./stores.js";

  let tab = $state("cells");
  let serverOk = $state(false);

  $effect(() => {
    checkHealth().then((ok) => (serverOk = ok));
  });
  async function checkHealth() {
    try {
      await api.health();
      return true;
    } catch {
      return false;
    }
  }
</script>

<header>
  <h1>⚡ SupercellD</h1>
  <nav>
    <button class:active={tab === "cells"} onclick={() => (tab = "cells")}>Cells</button>
    <button class:active={tab === "reader"} onclick={() => (tab = "reader")}>Reader</button>
    <button class:active={tab === "query"} onclick={() => (tab = "query")}>Query</button>
  </nav>
  <span class="status" class:up={serverOk}>
    {serverOk ? "server up" : "server down"}
  </span>
</header>

{#if !$selectedCell}
  <p class="hint">Select a cell first — see the Cells tab.</p>
{/if}

<main>
  {#if tab === "cells"}
    <Cells />
  {:else if tab === "reader"}
    <Reader cellId={$selectedCell} />
  {:else if tab === "query"}
    <Query cellId={$selectedCell} />
  {/if}
</main>

<style>
  :global(body) {
    margin: 0;
    background: #14161b;
    color: #e6e8ee;
    font-family: system-ui, -apple-system, "Segoe UI", sans-serif;
  }
  header {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.6rem 1.2rem;
    background: #1b1e26;
    border-bottom: 1px solid #2a2e3a;
  }
  h1 {
    font-size: 1rem;
    margin: 0;
  }
  nav {
    display: flex;
    gap: 0.4rem;
  }
  button {
    background: none;
    border: none;
    color: #9aa0b0;
    padding: 0.4rem 0.8rem;
    cursor: pointer;
    border-radius: 6px;
    font-size: 0.9rem;
  }
  button.active {
    background: #2a2e3a;
    color: #e6e8ee;
  }
  .status {
    margin-left: auto;
    font-size: 0.75rem;
    color: #c0564f;
  }
  .status.up {
    color: #5fae6c;
  }
  main {
    padding: 1.2rem 1.5rem;
  }
  .hint {
    color: #9aa0b0;
    font-style: italic;
    padding: 0.4rem 1.5rem;
  }
</style>
