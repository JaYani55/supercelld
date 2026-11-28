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