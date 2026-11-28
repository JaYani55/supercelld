<script>
  import { api } from "../api.js";
  import { selectedCell } from "../stores.js";
  import { marked } from "marked";

  let notes = $state([]);
  let selected = $state(null); // { meta, raw }
  let view = $state("rendered"); // rendered | source
  let error = $state("");
  let notice = $state("");
  let html = $state("");
  let busy = $state(false);

  // Editor state: null when closed, else { path, isNew, content }.
  let editing = $state(null);
  let previewHtml = $state("");

  const BLANK = (title) =>
    `---\ntitle: ${title}\ntopics: []\n---\n\n`;

  async function loadList() {
    if (!$selectedCell) return;
    error = "";
    try {
      notes = await api.listNotes($selectedCell);
      if (notes.length === 0) {
        selected = null;
      } else if (!selected || !notes.some((n) => n.path === selected.meta.path)) {
        await open(notes[0].path);
      }
    } catch (e) {
      error = String(e.message || e);
      notes = [];
    }
  }

  async function open(path) {
    try {
      selected = await api.readNote($selectedCell, path);
      // Rendered preview keeps the frontmatter visible for curation.
      html = marked.parse(selected.raw);
      editing = null;
    } catch (e) {
      error = String(e.message || e);
    }
  }

  function newNote() {
    selected = null;
    editing = { path: "", isNew: true, content: BLANK("Untitled") };
  }

  function editSelected() {
    if (!selected) return;
    editing = {
      path: selected.meta.path,
      isNew: false,
      content: selected.raw,
    };
  }

  // Keep the live preview in sync with the editor content.
  $effect(() => {
    if (editing) {
      previewHtml = marked.parse(editing.content);
    }
  });

  async function save() {
    if (!editing) return;
    busy = true;
    error = "";
    try {
      let path = editing.path.trim().replace(/\.md$/, "");
      if (!path) {
        // Derive the file name from the frontmatter title.
        const m = editing.content.match(/^---[\s\S]*?title:\s*(.+)$/m);
        path = (m?.[1] || "untitled").trim().toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "untitled";
      }
      await api.putNote($selectedCell, path, editing.content);
      editing = null;
      await loadList();
      await open(path);
    } catch (e) {
      error = String(e.message || e);
    } finally {
      busy = false;
    }
  }

  async function removeSelected() {
    if (!selected) return;
    busy = true;
    error = "";
    try {
      await api.deleteNote($selectedCell, selected.meta.path);
      selected = null;
      notes = await api.listNotes($selectedCell);
      if (notes.length) await open(notes[0].path);
    } catch (e) {
      error = String(e.message || e);
    } finally {
      busy = false;
    }
  }

  // Import .md files straight into the cell workspace (atomic commit each).
  async function importFiles(e) {
    const files = Array.from(e.target.files || []);
    if (!files.length) return;
    busy = true;
    error = "";
    notice = "";
    try {
      const withoutTopics = [];
      for (const f of files) {
        const stem = f.name.replace(/\.(md|markdown)$/i, "");
        const content = await f.text();
        const r = await api.putNote($selectedCell, stem, content);
        if (!r.topics?.length) withoutTopics.push(stem);
      }
      if (withoutTopics.length) {
        notice =
          `Imported, but these files have no frontmatter topics and are only indexed under their title ` +
          `(weak for CLEF): ${withoutTopics.join(", ")} — open each and add 'topics: [..]' to the frontmatter.`;
      }
      e.target.value = "";
      await loadList();
    } catch (e2) {
      error = String(e2.message || e2);
    } finally {
      busy = false;
    }
  }

  $effect(() => {
    if ($selectedCell !== undefined && $selectedCell !== null) {
      selected = null;
      editing = null;
      loadList();
    }
  });
</script>

{#if $selectedCell}
  {#if error}<p class="error">{error}</p>{/if}
  {#if notice}<p class="notice">{notice}</p>{/if}

  {#if editing}
    <!-- ============ editor mode ============ -->
    <div class="bar">
      <div class="edit-fields">
        {#if editing.isNew}
          <label>File name <input class="path" bind:value={editing.path} placeholder="auto from title" /></label>
        {:else}
          <code class="path">{editing.path}.md</code>
        {/if}
        <span class="hint">frontmatter: title + topics (comma list) — [[wikilinks]] become graph edges</span>
      </div>
      <div class="views">
        <button disabled={busy} onclick={save}>{busy ? "saving…" : "Save"}</button>
        <button disabled={busy} onclick={() => (editing = null)}>Cancel</button>
      </div>
    </div>
    <div class="editor">
      <textarea
        bind:value={editing.content}
        spellcheck="false"
        placeholder="---&#010;title: My note&#010;topics: [rust]&#010;---&#010;&#010;# Heading&#010;&#010;Body text with a [[Wikilink]]."
      ></textarea>
      <article class="md preview">{@html previewHtml}</article>
    </div>
  {:else}
    <!-- ============ reader mode ============ -->
    <div class="bar">
      <div class="views">
        <button class="primary" onclick={newNote}>＋ New note</button>
        <label class="import">
          ⬆ Import .md files
          <input type="file" multiple accept=".md,.markdown" onchange={importFiles} />
        </label>
      </div>
      {#if selected}
        <div class="views">
          <button class="primary" onclick={editSelected}>Edit</button>
          <button class="danger" disabled={busy} onclick={removeSelected}>Delete</button>
          <button class:active={view === "rendered"} onclick={() => (view = "rendered")}>Rendered</button>
          <button class:active={view === "source"} onclick={() => (view = "source")}>Source</button>
        </div>
      {/if}
    </div>

    <div class="layout">
      <nav>
        <h2>Notes</h2>
        <ul>
          {#each notes as n (n.path)}
            <li>
              <button class:active={selected?.meta.path === n.path} onclick={() => open(n.path)}>
                {n.title}
                {#if n.topics.length}
                  <span class="topics">{n.topics.join(", ")}</span>
                {/if}
              </button>
            </li>
          {:else}
            <li class="empty">No notes in this cell yet.</li>
          {/each}
        </ul>
      </nav>

      <section>
        {#if selected}
          <h2>{selected.meta.title}</h2>
          <p class="links">
            {#each selected.meta.links as l}
              <span class="topic">[[{l}]]</span>
            {/each}
          </p>
          {#if view === "rendered"}
            <article class="md">{@html html}</article>
          {:else}
            <pre class="source">{selected.raw}</pre>
          {/if}
        {:else}
          <p class="empty">Create a note or select one.</p>
        {/if}
      </section>
    </div>
  {/if}
{:else}
  <p class="empty">Select a cell on the Cells tab.</p>
{/if}

<style>
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    margin-bottom: 0.8rem;
  }
  .bar h2 {
    margin: 0;
  }
  .views {
    display: flex;
    gap: 0.4rem;
  }
  .views button {
    background: #1b1e26;
    border: 1px solid #2a2e3a;
    color: #9aa0b0;
    border-radius: 6px;
    padding: 0.3rem 0.7rem;
    cursor: pointer;
  }
  .views button.active {
    color: #e6e8ee;
    border-color: #4a7dd6;
  }
  .views button.primary {
    color: #e6e8ee;
    border-color: #4a7dd6;
  }
  .views button.danger {
    color: #e07168;
    border-color: #5a3230;
  }
  .import {
    background: #1b1e26;
    border: 1px solid #2a2e3a;
    color: #9aa0b0;
    border-radius: 6px;
    padding: 0.3rem 0.7rem;
    cursor: pointer;
  }
  .import input {
    display: none;
  }
  .edit-fields {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }
  .edit-fields label {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    font-size: 0.85rem;
    color: #9aa0b0;
  }
  .path {
    background: #1b1e26;
    border: 1px solid #2a2e3a;
    border-radius: 6px;
    color: inherit;
    padding: 0.25rem 0.5rem;
    font-size: 0.85rem;
  }
  .hint {
    font-size: 0.75rem;
    color: #6f7690;
  }
  .editor {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 1rem;
    height: calc(100vh - 220px);
  }
  .editor textarea {
    background: #1b1e26;
    border: 1px solid #2a2e3a;
    border-radius: 8px;
    color: inherit;
    padding: 0.9rem 1rem;
    font-family: ui-monospace, Consolas, monospace;
    font-size: 0.85rem;
    line-height: 1.5;
    resize: none;
    outline: none;
  }
  .editor textarea:focus {
    border-color: #4a7dd6;
  }
  .preview {
    overflow: auto;
    margin: 0;
  }
  .layout {
    display: grid;
    grid-template-columns: 240px 1fr;
    gap: 1.5rem;
  }
  nav ul {
    list-style: none;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  nav button {
    width: 100%;
    text-align: left;
    background: #1b1e26;
    border: 1px solid #2a2e3a;
    border-radius: 6px;
    color: inherit;
    padding: 0.45rem 0.7rem;
    cursor: pointer;
    display: flex;
    flex-direction: column;
  }
  nav button.active {
    border-color: #4a7dd6;
  }
  .topics {
    font-size: 0.7rem;
    color: #6f7690;
  }
  article.md {
    background: #1b1e26;
    border: 1px solid #2a2e3a;
    border-radius: 8px;
    padding: 1rem 1.2rem;
    line-height: 1.55;
  }
  article.md :global(h1) {
    margin-top: 0;
  }
  article.md :global(code) {
    background: #232733;
    padding: 0.1rem 0.3rem;
    border-radius: 4px;
  }
  .source {
    background: #1b1e26;
    border: 1px solid #2a2e3a;
    border-radius: 8px;
    padding: 1rem 1.2rem;
    white-space: pre-wrap;
    font-size: 0.85rem;
    color: #c8ccd8;
  }
  .links {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    margin: 0.3rem 0 0.8rem;
  }
  .topic {
    background: #232733;
    border-radius: 999px;
    padding: 0.12rem 0.55rem;
    font-size: 0.75rem;
  }
  .error {
    color: #e07168;
  }
  .notice {
    color: #d6a24a;
  }
  .empty {
    color: #6f7690;
  }
</style>
