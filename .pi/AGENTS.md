# Pluracon Agent Configuration

This pi agent configuration connects to the **Pluracon Specy** platform by default.

## Connection

- **Base URL:** `https://console.pluracon.org` (override with `PLURACON_BASE_URL`)
- **MCP endpoint:** `https://console.pluracon.org/mcp` (override with `PLURACON_MCP_URL`)
- **Bridge extension:** `extensions/pluracon-mcp/` — connects at session start and
  registers every available Specy MCP tool as a native pi tool.

## Authentication

Specy uses **Supabase Auth as the central OAuth 2.1 Authorization Server**
(Authorization Code + PKCE; the password grant is disabled).

- Specy's `/mcp` endpoint requires a bearer token for **every** MCP POST — including
  `initialize` — so the bridge exposes no tools until authenticated (published draft
  tools are never exposed; after login the token's roles/tenant determine which
  published public and closed tools appear).
- Interactive use: run `/pluracon-login` — the browser-based OAuth 2.1 + PKCE flow
  completes automatically; tokens are stored in `~/.pi/agent/pluracon-auth.json` and
  refreshed silently.
- Headless / machine accounts: set `PLURACON_MCP_TOKEN` to a Supabase access token
  (provision a dedicated agent account with the `agent` role, per the Specy docs).

**Never** paste tokens, JWTs, or authorization codes into chat.

## Commands

| Command | Purpose |
|---|---|
| `/pluracon-login` | Run the OAuth 2.1 browser login |
| `/pluracon-status` | Show connection, auth mode, and exposed tool count |
| `/pluracon-reconnect` | Re-list tools and register newly published ones |
| `/pluracon-logout` | Remove stored tokens |

## Working with Specy

Start every CMS-related task with the `start_here` tool, then follow the skill
`pluracon-mcp` (`skills/pluracon-mcp/SKILL.md`) for the full workflow
(schema creation → frontend registration → content creation → health check).
