# Technical Specifications & Third-Party Integrations

## Core Infrastructure (celld Fleet)

- **Compute**: one **celld Rust daemon per server** (Docker or bare-metal),
  embedding **V8**, **SQLite**, and **LTX replication**; executes standard
  `wrangler.json` Worker bundles.
- **Storage & coordination**: every node points at a **single S3-compatible
  bucket** (MinIO, Garage, or Cloudflare R2) holding Worker deployments, cell
  ownership leases (conditional compare-and-swap writes), and continuous LTX
  SQLite transaction logs — **no Raft, etcd, or separate control plane**.
- **Durability**: writes are replicated as **LTX segments to peer nodes or
  the bucket before being acknowledged (RPO=0)**; individual compute nodes
  are completely replaceable.
- **Control plane**: a celld-hosted **D1** database stores marketplace
  accounts, API keys, and which KBs each buyer agent has purchased.

## Ingress & Integrations

- **TLS / ingress**: Caddy or Traefik terminates TLS and forwards MCP requests
  to a **stateless Router Worker** running on celld.
- **Query classifier: CLEF** (`cloudflare_clef-flash`) — a single decision
  model served locally through LM Studio (`http://127.0.0.1:1234`).
  - Decision models are **not** served at `/v1/chat/completions` (which
    errors with "No models loaded"). The contract is
    `POST /v1/decisions` with `{model, input: [{role, content}],
    questions: [{type: "choice", instructions, choices: [{value}]}]}`;
    `system` role messages are rejected in `input`.
  - The reply carries a probability distribution over choices plus a
    `confidence` — high confidence = narrow lookup (depth 0), low confidence
    = broad question (depth 1–3, multiple entry notes).
  - Models in the catalog still need loading (`lms load` or a probe request).
- **Cache**: **Valkey** or **celld KV** placed in front of the Router Worker
  to absorb high-concurrency read spikes on hot KBs.
- **Client tooling**: **Obsidian** plugin ("Publish KB") + REST automations
  pushing into the `/Inbox` staging folder.
- **Protocol**: buyer agents connect over **MCP**; active sessions can receive
  update notifications via **WebSocket/SSE**.

## Prototype Implementation (current state)

### HTTP API — `crates/supercelld` (axum, `127.0.0.1:8787`)

| Route | Purpose |
|---|---|
| `POST /cells` | Create a KB cell: workspace dir (`notes/` + `graph.db`), spin up, activate CLEF. 409 on duplicate |
| `GET /cells`, `GET /cells/:id` | List / inspect cells + CLEF status |
| `POST /cells/:id/notes` | Write one `.md` note (frontmatter `title:`/`topics:`, `[[wikilinks]]`) → atomic graph commit. Response carries `warning` when the note has no topics |
| `GET /cells/:id/notes`, `GET /cells/:id/notes/:note` | Reader: list notes / read raw Markdown |
| `DELETE /cells/:id/notes/:note` | Delete note file + graph rebuild |
| `POST /cells/:id/publish` | Rebuild nodes/edges/chunks/FTS5/Topic Index in one transaction |
| `POST /cells/:id/query` | CLEF adaptive retrieval → bounded `WITH RECURSIVE` traversal. Hop-0 nodes return full Markdown, deeper hops summaries |
| `GET /cells/:id/logs` | **Processing-logs bundle** `{cell, bundle, logs[]}` — newest-first `{ts, action, bundle, detail}` |
| `GET /cells/:id/health`, `GET /health` | Cell / server health incl. CLEF activation |

- CORS is enabled (`tower-http`): the Tauri webview origin differs from the
  API origin.
- Env config: `SUPERCELLD_DATA_DIR`, `SUPERCELLD_CLEF_URL`,
  `SUPERCELLD_CLEF_MODEL`, `SUPERCELLD_PORT`.
- `load_state` re-opens existing cells on disk and spins them up in the
  background (graph rebuild + CLEF activation).

### Desktop shell — `apps/desktop` (Tauri 2 + Svelte 5)

- Runs `supercelld::serve` **in-process** on Tauri's async runtime; the same
  binary API stays available for external agent clients.
- Cells live under `%APPDATA%\org.supercelld.desktop\cells\` (not the
  headless server's CWD-relative dir).
- UI tabs: **Cells** (create/select + Topic Index + CLEF badge), **Reader**
  (Markdown reader/editor with live preview, new note, edit, delete, multi-file
  `.md` import), **Query** (question → CLEF decision panel → results +
  **Processing Logs** panel, live-polled every 2 s).
- Dev: `npm run tauri dev` in `apps/desktop` (Vite on :5173; the Vite file
  watcher ignores `src-tauri/` — watching Cargo's target dir crashes with
  EBUSY on Windows). The lib target is named `supercelld_desktop_lib` to
  avoid the bin/lib `.pdb` output collision on Windows.
- Svelte 5 runes mode: event attributes (`onclick`, `onsubmit`), no `on:`
  directives, no `|preventDefault` modifiers on attributes.

## Operations
- [INSERT_ANALYTICS_SERVICE]