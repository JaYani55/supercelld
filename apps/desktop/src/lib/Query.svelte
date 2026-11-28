<script>
  import { api } from "../api.js";
  import { selectedCell } from "../stores.js";
  import { marked } from "marked";

  let question = $state("");
  let busy = $state(false);
  let error = $state("");
  let answer = $state(null); // full query response
  let logs = $state([]); // processing-logs bundle
  let showLogs = $state(true);
  let lastLogTs = $state(0); // highlight entries newer than this

  async function loadLogs() {
    if (!$selectedCell) return;
    try {
      logs = await api.logs($selectedCell);
    } catch {
      /* cell may be gone; keep old logs */
    }
  }

  // Poll the processing-logs bundle so the view stays live.
  $effect(() => {
    if (!$selectedCell) return;
    logs = [];
    loadLogs();
    const t = setInterval(loadLogs, 2000);
    return () => clearInterval(t);
  });

  function fmtTime(ts) {
    const d = new Date(ts);
    return d.toLocaleTimeString([], { hour12: false }) + "." + String(d.getMilliseconds()).padStart(3, "0");
  }

  function fmtDetail(detail) {
    if (typeof detail === "string") return detail;
    return JSON.stringify(detail, null, 0);
  }

  async function ask() {
    if (!question.trim() || !$selectedCell) return;
    busy = true;
    error = "";
    answer = null;
    lastLogTs = logs.length ? logs[0].ts : Date.now();
    try {
      answer = await api.query($selectedCell, question.trim());
    } catch (e) {
      error = String(e.message || e);
    } finally {
      busy = false;
    }
  }

  function resultHtml(r) {
    return marked.parse(r.content || r.summary || "");
  }
</script>

{#if $selectedCell}
  <form onsubmit={(e) => { e.preventDefault(); ask(); }}>
    <input
      placeholder={$selectedCell === "kb_rust-kb"
        ? "e.g. What is a lifetime in Rust?"
        : "Ask the knowledge base…"}
      bind:value={question}
    />
    <button type="submit" disabled={busy || !question.trim()}>
      {busy ? "querying…" : "Query"}
    </button>
  </form>

  {#if error}<p class="error">{error}</p>{/if}

  {#if answer}
    <section class="clef">
      <h3>CLEF decision <span class="mode">{answer.clef.mode}</span></h3>
      <p class="raw">{answer.clef.raw}</p>
      <div class="decision">
        <span class="topic" class:deep={answer.clef.decision.depth > 1}>
          depth {answer.clef.decision.depth}
        </span>
        {#each answer.clef.decision.entry_notes as en}
          <span class="topic">entry: {en}</span>
        {/each}
        <span class="topic">max_nodes {answer.clef.decision.max_nodes}</span>
      </div>
    </section>

    <section class="results">
      <h3>{answer.results.length} node{answer.results.length === 1 ? "" : "s"}</h3>
      {#each answer.results as r (r.path)}
        <article>
          <header>
            <strong>{r.title}</strong>
            <span class="hop" class:primary={r.hop === 0}>
              {r.hop === 0 ? "entry · full markdown" : `hop ${r.hop} · summary`}
            </span>
          </header>
          <div class="md">{@html resultHtml(r)}</div>
        </article>
      {:else}
        <p class="empty">No nodes reached — check the cell's graph.</p>
      {/each}
    </section>
  {/if}

  <!-- Processing logs bundle: every action inside this cell, newest first -->
  <section class="logs">
    <header class="logs-bar">
      <h3>Processing logs</h3>
      <span class="bundle">{logs.length} entries</span>
      <label class="toggle">
        <input type="checkbox" bind:checked={showLogs} />
        live (2s)
      </label>
    </header>
    {#if showLogs}
      <ol>
        {#each logs as l (l.ts + l.action)}
          <li class:hot={l.ts > lastLogTs}>
            <span class="ts">{fmtTime(l.ts)}</span>
            <span class="action">{l.action}</span>
            <span class="detail">{fmtDetail(l.detail)}</span>
          </li>
        {:else}
          <li class="empty">No activity recorded in this cell yet.</li>
        {/each}
      </ol>
    {/if}
  </section>
{:else}
  <p class="empty">Select a cell on the Cells tab.</p>
{/if}

<style>
  form {
    display: flex;
    gap: 0.5rem;
    margin-bottom: 1rem;
  }
  input {
    flex: 1;
    background: #1b1e26;
    border: 1px solid #2a2e3a;
    border-radius: 6px;
    color: inherit;
    padding: 0.6rem 0.8rem;
    font-size: 0.95rem;
  }
  button {
    background: #2a4a7d;
    border: none;
    border-radius: 6px;
    color: #fff;
    padding: 0.6rem 1rem;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
  }
  .clef {
    background: #1b1e26;
    border: 1px solid #2a2e3a;
    border-radius: 8px;
    padding: 0.7rem 1rem;
    margin-bottom: 1rem;
  }
  .clef h3 {
    margin: 0 0 0.4rem;
    font-size: 0.9rem;
  }
  .mode {
    background: #2a4a7d;
    border-radius: 999px;
    padding: 0.1rem 0.5rem;
    font-size: 0.72rem;
    font-weight: normal;
  }
  .raw {
    font-family: monospace;
    font-size: 0.78rem;
    color: #9aa0b0;
    margin: 0 0 0.5rem;
  }
  .decision {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
  .topic {
    background: #232733;
    border-radius: 999px;
    padding: 0.15rem 0.6rem;
    font-size: 0.78rem;
  }
  .topic.deep {
    background: #4a3550;
  }
  .results article {
    background: #1b1e26;
    border: 1px solid #2a2e3a;
    border-radius: 8px;
    padding: 0.7rem 1rem;
    margin-bottom: 0.7rem;
  }
  .results header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 0.4rem;
  }
  .hop {
    font-size: 0.72rem;
    color: #6f7690;
  }
  .hop.primary {
    color: #5fae6c;
  }
  .md {
    line-height: 1.5;
    font-size: 0.92rem;
  }
  .error,
  .empty {
    color: #e07168;
  }
  .empty {
    color: #6f7690;
  }
  /* Processing logs bundle */
  .logs {
    margin-top: 1.4rem;
  }
  .logs-bar {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }
  .logs-bar h3 {
    margin: 0;
    font-size: 0.9rem;
  }
  .bundle {
    font-size: 0.72rem;
    color: #6f7690;
    font-family: monospace;
  }
  .toggle {
    margin-left: auto;
    font-size: 0.75rem;
    color: #9aa0b0;
    display: flex;
    gap: 0.3rem;
    align-items: center;
  }
  .logs ol {
    list-style: none;
    margin: 0.6rem 0 0;
    padding: 0;
    max-height: 260px;
    overflow-y: auto;
    border: 1px solid #2a2e3a;
    border-radius: 8px;
    background: #1b1e26;
  }
  .logs li {
    display: flex;
    gap: 0.7rem;
    padding: 0.3rem 0.7rem;
    font-family: ui-monospace, Consolas, monospace;
    font-size: 0.78rem;
    border-bottom: 1px solid #22252e;
    align-items: baseline;
  }
  .logs li:last-child {
    border-bottom: none;
  }
  .logs li.hot {
    background: #20293c;
  }
  .logs .ts {
    color: #6f7690;
    flex: none;
  }
  .logs .action {
    color: #7ea1d6;
    flex: none;
    min-width: 9.5rem;
  }
  .logs .detail {
    color: #c8ccd8;
    word-break: break-all;
    white-space: pre-wrap;
  }
</style>
