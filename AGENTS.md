# AGENTS.md — Agent Entry Point

This file is the **index and router** for agent knowledge. It does not hold
documentation itself — all documentation lives in the knowledge base under
`.kb/`. When an agent learns a durable project fact, it **writes it into the
appropriate `.kb` file**, never into this file.

## Knowledge Base Index (`.kb/`)

| Path | Purpose | Write here when… |
|---|---|---|
| `.kb/00_CORE/CORE.md` | Brand identity, project mission & core rules | Adding or changing project goals, naming, or non-negotiable guidelines |
| `.kb/01_Ontology/ONTOLOGY.md` | Content ontology & schema mapping | Defining or changing data models, collections, schemas, or content structure |
| `.kb/02_Components/COMPONENTS.md` | UI component registry | Adding, removing, or changing shared UI components |
| `.kb/02_Components/Specy.md` | Technical specifications & third-party integrations | Documenting external services, APIs, protocols, and integration points |
| `.kb/03_Documentation/README.md` | Project documentation & user workflows | Capturing workflows, runbooks, and process documentation |
| `.kb/04_Changelog/CHANGELOG.md` | System changelog | Recording every meaningful change with a short summary |
| `.kb/RAW/` | Unsorted raw notes and scratch material | Staging rough notes before they are filed into a numbered folder |

## Routing Rules

1. **One fact, one home.** Every durable fact is documented in exactly one
   `.kb` file. Never duplicate content across files; cross-reference instead
   (e.g. "See `01_Ontology/ONTOLOGY.md`").
2. **This file stays thin.** `AGENTS.md` only maintains the index and routing
   rules above. If a new `.kb` file or folder is created, add exactly one row
   to the index table.
3. **Changelog discipline.** After any change that affects structure, schemas,
   integrations, or workflows, append a dated entry to
   `.kb/04_Changelog/CHANGELOG.md` and update the touched file(s).
4. **RAW is staging only.** Anything left in `.kb/RAW/` must eventually be
   promoted into a numbered folder or deleted. RAW is not a final home.
5. **No secrets in `.kb`.** Never write tokens, keys, passwords, or connection
   strings into any `.kb` file — reference the environment variable instead.
6. **Placeholders mean "not yet learned".** Template placeholders such as
   `[INSERT_...]` mark facts the agent has not yet established. Replace them
   with real content as the facts are learned; never leave stale placeholders
   next to real content describing the same topic.

## Project Context (pointer)

For the codebase itself — crates, docs, and examples — start with the
repository `README.md` and `docs/`. Agent-facing knowledge about the
architecture and runtime behaviour is filed under `.kb/` per the routing
rules above.
