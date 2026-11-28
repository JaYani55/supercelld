---
name: pluracon-mcp
description: Use when working with the Pluracon Specy CMS through its MCP tools — checking available tools, authenticating, creating schemas, or diagnosing 401 authentication errors.
---

# Skill: Pluracon Specy MCP

The Specy MCP server (base URL `https://console.pluracon.org`, MCP endpoint `/mcp`) is
bridged into pi by the `pluracon-mcp` extension. Its tools are registered as native pi
tools at session start — call them like any built-in tool.

## Core rules

1. Call `start_here` first when a task involves the Specy CMS — it returns the current
   workflow and auth model.
2. Never ask the user to paste tokens, JWTs, or authorization codes into chat.
3. On any 401 / authentication error from a Pluracon tool: tell the user to run
   `/pluracon-login` (browser-based OAuth 2.1 + PKCE). For headless setups the
   `PLURACON_MCP_TOKEN` environment variable is used instead.
4. The Specy MCP endpoint requires a bearer token for every MCP POST (initialize
   included) — anonymous requests are answered with `401` plus an RFC 9728
   `WWW-Authenticate` challenge. Until authenticated, the bridge exposes no tools.
   After `/pluracon-login` the tool list is caller-dependent: the token's roles and
   tenant determine which published public and closed tools appear.
   The mutation tools `create_schema`, `start_schema_registration`,
   `register_frontend`, and `create_page` are only available authenticated.

## Commands

| Command | Purpose |
|---|---|
| `/pluracon-login` | Browser-based OAuth 2.1 login; tokens stored in `~/.pi/agent/pluracon-auth.json` |
| `/pluracon-status` | Show connection, auth mode, and tool count |
| `/pluracon-reconnect` | Re-list tools and register anything newly published |
| `/pluracon-logout` | Delete stored tokens |

## Typical frontend-generation workflow

1. `start_here` — orientation and auth model.
2. Complete OAuth if the Worker returns a 401 challenge (user runs `/pluracon-login`).
3. `list_schemas` / `get_schema_spec` — inspect existing patterns.
4. `create_schema` — create the schema for the authenticated tenant.
5. `start_schema_registration` — generate the registration code programmatically.
6. `register_frontend` — prefer the `targets` format (never register browser fragments
   like `/#posts` as host paths).
7. `create_page` — create content validated against the schema.
8. `check_health` — verify the registered frontend is reachable.

## Related

- Bridge/client mechanics, error playbook, headless usage: `mcp-client` skill
- Connection defaults and auth model: `AGENTS.md` in the template root
