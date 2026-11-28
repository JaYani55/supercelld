# System Changelog

## [Initial Setup]
- Initialized repository scaffold from `Astro_Pluracon_Template`.

## [SupercellD Architecture]
- Documented SupercellD system architecture across the knowledge base:
  celld fleet core infrastructure, creator ingestion pipeline (Obsidian →
  cell), buyer agent MCP query flow with CLEF adaptive retrieval, and
  scaling/lifecycle. Defined KB vs. `.kb` naming rule in `00_CORE/CORE.md`
  and the KB cell SQLite data ontology in `01_Ontology/ONTOLOGY.md`.

## [Prototype]
- Added `crates/supercelld` prototype: HTTP API to create KB cells with a
  local `.md` notes workspace + SQLite graph DB (nodes, edges, chunks,
  FTS5, Topic Index), atomic graph commit on publish, and CLEF adaptive
  retrieval through local LM Studio `/v1/decisions`.
- Discovered and documented the LM Studio decision-model contract
  (`POST /v1/decisions`) in `02_Components/Specy.md`; CLEF confidence maps
  to adaptive depth (high = narrow/depth 0, low = broad/depth 1–3).

## [Desktop Prototype]
- Refactored `crates/supercelld` into lib + bin; added reader endpoints
  (list/read/delete notes), CORS for the Tauri webview, and the per-cell
  **processing-logs** bundle (`GET /cells/:id/logs`) with entries for
  cell_created, graph_committed, clef_activated, note_written/deleted,
  query_received, clef_decision, query_completed.
- Added `apps/desktop`: Tauri 2 shell (embedded server, lib renamed
  `supercelld_desktop_lib` for the Windows .pdb collision, Vite watcher
  ignores `src-tauri/` against EBUSY) + Svelte 5 UI with Cells / Reader
  (editor, live preview, .md import) / Query (CLEF decision panel + live
  Processing Logs) tabs. Documented in `02_Components/Specy.md` and
  `03_Documentation/README.md`.
- Fixed unqueryable topicless notes: notes without `topics:` frontmatter
  are now indexed under their title (Topic Index guarantee, rule added to
  `00_CORE/CORE.md`, schema note in `01_Ontology/ONTOLOGY.md`); the write
  API returns a `warning` and the UI shows an import notice.