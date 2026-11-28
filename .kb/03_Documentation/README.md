# Project Documentation

## User Workflows

### 1. Creator Ingestion Pipeline (Obsidian → Cell)

1. **Unstructured dump & AI structuring** — creators drop raw documents into
   the KB client, or push them via REST automations into the `/Inbox` staging
   folder. An AI sorter structures them into Markdown notes with YAML
   frontmatter and `[[wikilinks]]`.
2. **Human curation** — the creator reviews and refines the graph structure
   visually in Obsidian.
3. **Incremental sync** — clicking **"Publish KB"** in the Obsidian plugin
   hashes changed notes, reads Obsidian's `resolvedLinks` graph, and sends a
   minimal JSON diff (upserts + deletes) to celld.
4. **Atomic cell commit** — the target `kb_<id>` cell updates its local
   SQLite tables (nodes, edges, chunks, FTS5, Topic Index) in a **single
   transaction**. celld persists the LTX log to S3, making the updated KB
   live immediately.

### 2. Buyer Agent Query Flow (MCP)

1. **Ingress & routing** — Caddy/Traefik terminates TLS and forwards MCP
   requests to a stateless Router Worker on celld. The Router verifies the
   buyer's API key against D1 and fans out multi-KB queries in parallel
   (`Promise.all`) to each purchased `kb_<id>` cell.
2. **Adaptive retrieval (inside the cell):**
   - **Vectorless mode (recommended MVP)** — the CLEF classifier model reads
     the KB's Topic Index and returns `entry_notes`, an adaptive depth
     (0 for narrow lookups, 1–3 for broad questions), and a `max_nodes` cap.
   - **Hybrid vector mode (optional)** — SQLite FTS5 runs alongside
     in-memory Int8 vector BLOBs loaded when the cell wakes.
3. **Graph traversal** — SQLite executes a bounded `WITH RECURSIVE` query
   over the `edges` (`[[wikilinks]]`) table in sub-millisecond local calls,
   returning **full Markdown for primary nodes** and **summaries for deeper
   hops**.
4. **Live session updates** — because the cell is the single source of
   truth, any running agent session gets newly published knowledge on its
   very next MCP tool call; active WebSocket/SSE sessions can receive
   update notifications.

### 3. Scaling & Lifecycle

- **Idle KBs** — inactive cells automatically evict to object storage,
  consuming near-zero RAM until a buyer agent queries them.
- **Hot KBs** — each cell is single-threaded; a Valkey or celld KV cache in
  front of the Router Worker absorbs high-concurrency read spikes without
  bottlenecking popular KBs.