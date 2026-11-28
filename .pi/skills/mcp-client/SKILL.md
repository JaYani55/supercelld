---
name: mcp-client
description: Use when calling Pluracon Specy MCP tools, diagnosing connection or authentication problems (401, tool not found, network errors), or explaining how the MCP bridge in this agent template works.
---

# Skill: MCP Client Usage

The `pluracon-mcp` bridge extension (`extensions/pluracon-mcp/`) connects pi to the
Specy MCP server at session start and registers every tool it exposes as a native
pi tool. Call them like built-in tools — no special invocation needed.

## How the bridge works

1. On `session_start` the bridge performs the MCP handshake
   (`initialize` → `notifications/initialized` → `tools/list`) against
   `https://console.pluracon.org/mcp` (configurable via `PLURACON_BASE_URL`
   or `PLURACON_MCP_URL`).
2. Each listed tool is registered with its original name
   (`start_here`, `create_schema`, `check_health`, …). Name collisions with
   built-in tools are resolved with a `pluracon_` prefix.
3. Tool arguments are validated against the tool's own JSON Schema; the bridge
   forwards them verbatim as `tools/call` arguments.
4. Token resolution order: `PLURACON_MCP_TOKEN` env var → stored OAuth 2.1 tokens
   (`~/.pi/agent/pluracon-auth.json`, refreshed silently) → anonymous.

## Exposure rules (why a tool may be missing)

- Specy's `/mcp` endpoint requires a bearer token for **every** MCP POST,
  including `initialize`. Anonymous callers get `401` with an RFC 9728
  `WWW-Authenticate` challenge — the bridge exposes **no tools** until authenticated.
- The tool list is caller-dependent: the token's roles and tenant binding decide
  which published public and closed entries appear.
- Draft entries are never exposed. Newly published entries only appear after a
  reconnect — the bridge does not poll.

## Command reference

| Command | When to use |
|---|---|
| `/pluracon-login` | No tools exposed, or a call returned a 401 authentication error. Runs the browser-based OAuth 2.1 + PKCE flow. |
| `/pluracon-status` | Diagnose: shows worker URL, MCP endpoint, connection state, auth mode, token file path, exposed tool count. |
| `/pluracon-reconnect` | After publishing new MCP entries in the CMS, or after `/pluracon-login`, to refresh the tool list without restarting pi. |
| `/pluracon-logout` | Remove stored tokens (e.g. before switching accounts). |

## Error handling playbook

| Symptom | Cause | Action |
|---|---|---|
| "Pluracon MCP requires authentication (401)" at startup | No valid token yet | Ask the user to run `/pluracon-login`; for headless setups set `PLURACON_MCP_TOKEN` |
| Authentication error on a specific tool call | Token expired and refresh failed, or the tool was closed after publish | `/pluracon-login` again, then `/pluracon-reconnect` |
| Tool name not found | Entry unpublished/renamed, or tool list stale | `/pluracon-reconnect`; verify the entry is `published` in the CMS at `/mcp` |
| `MCP endpoint returned HTTP 4xx/5xx` | Server-side problem | `/pluracon-reconnect` once; if it persists, report the Specy worker status to the operator |
| Tool call returned `isError: true` | The Specy tool itself rejected the input (validation, unknown slug, tenant mismatch) | Read the returned message, fix the arguments, retry |

Never retry a failing call in a loop, and never paste tokens, JWTs, or
authorization codes into chat or logs.

## Headless / machine accounts

- Set `PLURACON_MCP_TOKEN` to a valid Supabase access token (provision a dedicated
  account with the `agent` role per the Specy docs).
- `/pluracon-login` is interactive-only; in non-interactive modes it tells you to use
  the env var instead.
- Tokens expire after ~1 hour; the bridge refreshes stored tokens automatically.
  Env-var tokens are never refreshed — rotate them externally.

## Adding another MCP server

The bridge reads its endpoint from the environment, so a second deployment is a
matter of configuration, not code. Run pi with a different
`PLURACON_BASE_URL`/`PLURACON_MCP_URL` to point at another Specy deployment. To
bridge a genuinely different MCP server, extend `mcp.ts` — it implements the
standard Streamable-HTTP subset (`initialize`, `tools/list`, `tools/call`) and is
reusable as-is.

## Related

- Specy workflow specifics (schema → registration → content): `pluracon-mcp` skill
- Connection defaults and auth model: `AGENTS.md` in the template root
