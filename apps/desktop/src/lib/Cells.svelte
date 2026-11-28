<script>
  import { api } from "../api.js";
  import { selectedCell } from "../stores.js";

  let cells = $state([]);
  let name = $state("");
  let busy = $state(false);
  let error = $state("");
  let health = $state(null); // clef status for selected cell

  async function refresh() {
    error = "";
    try {
      cells = await api.listCells();
    } catch (e) {
      error = String(e.message || e);
    }
  }
  refresh();

  async function create() {
    if (!name.trim()) return;
    busy = true;
    error = "";
    try {
      const cell = await api.createCell(name.trim());
      name = "";
      await refresh();
      select(cell.id);
    } catch (e) {
      error = String(e.message || e);
    } finally {
      busy = false;
    }
  }

  async function select(id) {
    selectedCell.set(id);
    health = null;
    try {
      health = await api.cellHealth(id);
    } catch {
      health = null;
    }
  }
</script>

<div class="layout">
  <section>
    <h2>Cells</h2>
    <ul>
      {#each cells as c (c.id)}
        <li>
          <button class:active={$selectedCell === c.id} onclick={() => select(c.id)}>
            <strong>{c.name}</strong>
            <span class="id">{c.id}</span>
          </button>
        </li>
      {/each}
      {#if cells.length === 0}
        <li class="empty">No cells yet — create one below.</li>
      {/if}
    </ul>

    <form onsubmit={(e) => { e.preventDefault(); create(); }}>
      <input placeholder="New KB name, e.g. Rust KB" bind:value={name} />
      <button type="submit" disabled={busy || !name.trim()}>
        {busy ? "spinning up…" : "Create cell"}
      </button>
    </form>
    {#if error}<p class="error">{error}</p>{/if}
  </section>

  {#if $selectedCell && health}
    <aside>
      <h2>Selected cell</h2>
      <p><code>{$selectedCell}</code></p>
      <p class="clef" class:active={health.clef.active}>
        CLEF {health.clef.active ? "active" : "inactive"} — {health.clef.detail}
      </p>
      <h3>Topic Index</h3>
      <div class="topics">
        {#each health.topic_index as t}
          <span class="topic">{t}</span>
        {:else}
          <span class="empty">empty — publish notes first</span>
        {/each}
      </div>
    </aside>
  {:else}
    <aside>
      <h2>Selected cell</h2>
      <p class="empty">Nothing selected.</p>
    </aside>
  {/if}
</div>

<style>
  .layout {
    display: grid;
    grid-template-columns: 1.6fr 1fr;
    gap: 2rem;
  }
  ul {
    list-style: none;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
  li button {
    width: 100%;
    text-align: left;
    background: #1b1e26;
    border: 1px solid #2a2e3a;
    border-radius: 8px;
    color: inherit;
    padding: 0.55rem 0.8rem;
    cursor: pointer;
    display: flex;
    justify-content: space-between;
  }
  li button.active {
    border-color: #4a7dd6;
  }
  .id {
    color: #6f7690;
    font-size: 0.78rem;
    align-self: center;
  }
  form {
    display: flex;
    gap: 0.5rem;
    margin-top: 1rem;
  }
  input {
    flex: 1;
    background: #1b1e26;
    border: 1px solid #2a2e3a;
    border-radius: 6px;
    color: inherit;
    padding: 0.5rem 0.7rem;
  }
  button {
    background: #2a4a7d;
    border: none;
    border-radius: 6px;
    color: #fff;
    padding: 0.5rem 0.9rem;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  aside {
    border-left: 1px solid #2a2e3a;
    padding-left: 1.5rem;
  }
  .topics {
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
  .clef {
    font-size: 0.82rem;
    color: #c0564f;
  }
  .clef.active {
    color: #5fae6c;
  }
  .error {
    color: #e07168;
  }
  .empty {
    color: #6f7690;
  }
  code {
    background: #1b1e26;
    padding: 0.1rem 0.4rem;
    border-radius: 4px;
  }
</style>
