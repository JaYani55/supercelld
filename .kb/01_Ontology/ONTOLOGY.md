# Content Ontology & Schema Mapping

## SupercellD Data Ontology (inside a KB cell)

Each `kb_<id>` cell stores one knowledge base as a document graph in local
SQLite. Creator-facing source format is **Markdown notes with YAML
frontmatter and `[[wikilinks]]`** (authored in Obsidian); the cell persists
the structured graph:

| Table / Index | Purpose |
|---|---|
| `nodes` | Knowledge documents: full Markdown content, one row per note |
| `edges` | Graph links derived from Obsidian `[[wikilinks]]` / `resolvedLinks` |
| `chunks` | Retrieval-sized text chunks of node content |
| `FTS5 index` | Full-text search over node/chunk content (hybrid vector mode) |
| `Topic Index` | Topic → entry-path mapping the CLEF classifier picks from. Notes without explicit `topics:` frontmatter are indexed under their title so every node stays reachable (see `00_CORE/CORE.md`) |
| Int8 vector BLOBs | Optional in-memory vectors loaded at cell wake (hybrid mode only) |

## Prototype Cell Schema (implemented in `crates/supercelld`)

The prototype implements the tables above with these concrete shapes:

- `nodes(id, path UNIQUE, title, content, summary, topics JSON)`
- `edges(src → nodes.id, dst → nodes.id, UNIQUE(src,dst))` — resolved
  case-insensitive `[[wikilinks]]`
- `chunks(id, node_id, idx, text)` + `chunks_fts` (FTS5 external content)
- `topic_index(topic PRIMARY KEY, entry_path)`
- Processing-logs: **not persisted** — an in-memory capped ring buffer
  (300 entries, newest first) served by `GET /cells/:id/logs`.

## Marketplace Ontology (control plane, celld-hosted D1)

- **Creator / buyer accounts** and **API keys**
- **Purchases**: which KBs each buyer agent has purchased

## Obsidian Source Schema

- Creators author raw notes; the AI sorter structures them into Markdown with
  YAML frontmatter and `[[wikilinks]]`.
- The Obsidian plugin reads the resolved `resolvedLinks` graph and publishes
  a minimal JSON diff (upserts + deletes) to celld.