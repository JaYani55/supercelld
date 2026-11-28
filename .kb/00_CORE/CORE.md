# System Core Guidelines

## 1. Brand Identity
- **Brand Name**: SupercellD
- **Primary Color**: [INSERT_PRIMARY_COLOR_HEX]
- **Secondary Color**: [INSERT_SECONDARY_COLOR_HEX]
- **Accent Color**: [INSERT_ACCENT_COLOR_HEX]
- **Typography / Fonts**: [INSERT_FONT_FAMILIES]
- **Tone of Voice**: [INSERT_TONE_DESCRIPTION]

## 2. Project Mission & Rules

### Mission
SupercellD is a system for **composable mini-agents and knowledge bases (KBs)**
that connect to an external agent over **MCP**. Each celld **cell** hosts one KB:
knowledge is stored as a graph of documents (**nodes**) connected by
**edges**, and all querying happens from outside over MCP.

Query routing is **adaptive**: the incoming MCP query prompt is first evaluated
by a single **classifier model (CLEF)**, which then chooses the appropriate
**topic** and **depth** from the KB's internal **Topic Index** — no vector
search is required for the recommended MVP path.

### Rules
- **Naming — KB vs. `.kb`:** A **KB** (capital letters) is a purchasable
  knowledge-base cell running on celld. **`.kb/`** (lowercase, dotted) is this
  repo's local documentation folder for agents. Never conflate the two.
- **Cells are the single source of truth.** Any running agent session sees
  newly published KB content on its very next MCP tool call.
- **Vectorless first.** The recommended MVP retrieval path is the CLEF
  classifier + Topic Index; vector search is an optional hybrid mode.
- **Every node is CLEF-reachable.** CLEF only reaches notes through the
  Topic Index, so a note without explicit `topics:` frontmatter is indexed
  under its title instead. Writers should still add real topics — title-only
  indexing is a safety net, not the goal.
- **Per-cell activity is logged.** Every action inside a cell (writes,
  commits, CLEF decisions, queries) lands in the cell's **processing-logs**
  bundle; never scatter cell telemetry into ad-hoc channels.
- **No external control plane.** Coordination lives in one S3-compatible
  bucket + conditional compare-and-swap leases; no Raft, etcd, or separate
  control-plane service.