/**
 * Pluracon Specy MCP Bridge
 * =========================
 *
 * Connects pi to the Specy MCP server (https://console.pluracon.org/mcp) and
 * exposes every available MCP tool as a native pi tool — no restart needed.
 *
 * Behavior follows the Specy exposure model:
 * - published public tools  → available anonymously
 * - published closed tools  → require a Supabase-issued access token
 *   (OAuth 2.1 Authorization Code + PKCE via /pluracon-login, or the
 *   PLURACON_MCP_TOKEN environment variable for machine accounts)
 * - draft tools             → never exposed
 *
 * Commands:
 *   /pluracon-login      Run the browser-based OAuth 2.1 + PKCE login
 *   /pluracon-logout     Delete the stored tokens
 *   /pluracon-status     Connection, auth state, and tool count
 *   /pluracon-reconnect  Re-list tools and register anything new
 */

import type { ExtensionAPI, ExtensionContext } from "@earendil-works/pi-coding-agent";
import { Type } from "typebox";
import { McpClient, McpAuthError, type McpTool } from "./mcp.js";
import {
	authFilePath,
	clearAuth,
	discover,
	getAccessToken,
	runLoginFlow,
	type DiscoveryInfo,
} from "./oauth.js";

const DEFAULT_BASE_URL = "https://console.pluracon.org";

/** Global (non-project) connection defaults, overridable per environment. */
function resolveConfig() {
	const baseUrl = (process.env.PLURACON_BASE_URL || DEFAULT_BASE_URL).replace(/\/$/, "");
	const mcpUrl = process.env.PLURACON_MCP_URL || `${baseUrl}/mcp`;
	return { baseUrl, mcpUrl };
}

export default function pluraconMcpBridge(pi: ExtensionAPI) {
	const { baseUrl, mcpUrl } = resolveConfig();

	const client = new McpClient(mcpUrl, () =>
		getAccessToken(() => discover(baseUrl)),
	);
	const registeredByMcpName = new Map<string, string>(); // MCP tool name → pi tool name
	const usedPiNames = new Set<string>();
	let toolCount = 0;
	let lastError: string | undefined;

	// ── Tool registration ────────────────────────────────────────────────

	function sanitizeName(name: string): string {
		const clean = name.trim().toLowerCase().replace(/[^a-z0-9_-]/g, "_");
		return clean || "pluracon_tool";
	}

	function uniqueName(name: string): string {
		let candidate = sanitizeName(name);
		const existing = new Set(pi.getAllTools().map((tool) => tool.name));
		if (!existing.has(candidate) && !usedPiNames.has(candidate)) return candidate;
		candidate = `pluracon_${candidate}`;
		let suffix = 2;
		while (existing.has(candidate) || usedPiNames.has(candidate)) {
			candidate = `pluracon_${sanitizeName(name)}_${suffix++}`;
		}
		return candidate;
	}

	function registerMcpTool(tool: McpTool): boolean {
		const piName = uniqueName(tool.name);
		registeredByMcpName.set(tool.name, piName);
		usedPiNames.add(piName);

		pi.registerTool({
			name: piName,
			label: tool.title ?? tool.name,
			description: tool.description ?? `Pluracon Specy MCP tool: ${tool.name}`,
			promptSnippet: `${tool.name}: ${tool.description ?? "Pluracon Specy MCP tool"}`,
			promptGuidelines: [
				`Use ${piName} for Specy CMS operations. If it fails with an authentication error, tell the user to run /pluracon-login (or set PLURACON_MCP_TOKEN for machine accounts).`,
			],
			// MCP input schemas are JSON Schema; Type.Unsafe wraps them for pi.
			parameters: Type.Unsafe<Record<string, unknown>>(tool.inputSchema ?? { type: "object" }),
			async execute(_toolCallId, params) {
				try {
					const result = await client.callTool(tool.name, (params ?? {}) as Record<string, unknown>);
					const text = formatContent(result.content);
					return {
						content: [{ type: "text", text }],
						details: { server: "pluracon", tool: tool.name, isError: result.isError },
					};
				} catch (error) {
					throw new Error(describeError(error, tool.name));
				}
			},
		});
		return true;
	}

	function formatContent(content: unknown[]): string {
		const parts = content.map((item: any) => {
			if (item?.type === "text" && typeof item.text === "string") return item.text;
			return JSON.stringify(item, null, 2);
		});
		return parts.join("\n\n") || "(empty tool result)";
	}

	function describeError(error: unknown, toolName: string): string {
		if (error instanceof McpAuthError) {
			toolCount = 0;
			return (
				`Pluracon MCP requires authentication (401). ` +
				`Run /pluracon-login to authenticate via OAuth 2.1 (the browser flow completes automatically), ` +
				`or set the PLURACON_MCP_TOKEN environment variable for machine accounts.`
			);
		}
		if (error instanceof Error) return error.message;
		return String(error);
	}

	// ── Connection lifecycle ─────────────────────────────────────────────

	async function connectAndRegister(ctx: ExtensionContext, silent: boolean): Promise<boolean> {
		try {
			const tools = await client.connect();
			let added = 0;
			for (const tool of tools) {
				if (registeredByMcpName.has(tool.name)) continue; // Already registered in this session.
				if (registerMcpTool(tool)) added++;
			}
			toolCount = tools.length;
			lastError = undefined;
			if (!silent) {
				ctx.ui.notify(
					`Pluracon MCP: connected to ${mcpUrl} — ${toolCount} tools available (${added} newly registered).`,
					"info",
				);
			}
			return true;
		} catch (error) {
			const isAuthError = error instanceof McpAuthError;
			lastError = describeError(error, "connection");
			if (!silent || isAuthError) {
				// Specy requires OAuth for MCP POST, so an anonymous caller always
				// gets the 401 challenge — inform, don't alarm.
				ctx.ui.notify(`Pluracon MCP: ${lastError}`, isAuthError ? "info" : "warning");
			}
			return false;
		}
	}

	pi.on("session_start", async (_event, ctx) => {
		await connectAndRegister(ctx, true);
	});

	pi.on("session_shutdown", async () => {
		client.reset();
	});

	// ── Commands ─────────────────────────────────────────────────────────

	pi.registerCommand("pluracon-login", {
		description: "Authenticate with Pluracon via OAuth 2.1 (browser + PKCE)",
		handler: async (_args, ctx) => {
			if (!ctx.hasUI) {
				ctx.ui.notify(
					"/pluracon-login needs an interactive session. For headless use set PLURACON_MCP_TOKEN instead.",
					"warning",
				);
				return;
			}
			try {
				ctx.ui.notify("Starting Pluracon OAuth flow — complete the sign-in in your browser…", "info");
				const auth = await runLoginFlow(baseUrl, (message) => ctx.ui.notify(message, "info"));
				client.reset();
				await connectAndRegister(ctx, true);
				ctx.ui.notify(
					`Pluracon: authenticated. Tokens stored at ${authFilePath()} (access token expires ` +
						`${auth.expiresAt ? new Date(auth.expiresAt).toLocaleTimeString() : "unknown"}).`,
					"info",
				);
			} catch (error) {
				ctx.ui.notify(`Pluracon login failed: ${error instanceof Error ? error.message : String(error)}`, "error");
			}
		},
	});

	pi.registerCommand("pluracon-logout", {
		description: "Remove stored Pluracon tokens",
		handler: async (_args, ctx) => {
			clearAuth();
			client.reset();
			ctx.ui.notify("Pluracon: tokens removed. The MCP endpoint now requires /pluracon-login again.", "info");
		},
	});

	pi.registerCommand("pluracon-status", {
		description: "Show Pluracon MCP connection status",
		handler: async (_args, ctx) => {
			const token = await getAccessToken(() => discover(baseUrl)).catch(() => undefined);
			const authMode = process.env.PLURACON_MCP_TOKEN
				? "PLURACON_MCP_TOKEN (environment)"
				: token
					? "OAuth 2.1 (stored tokens)"
					: "not authenticated (run /pluracon-login)";
			const lines = [
				`Worker base URL: ${baseUrl}`,
				`MCP endpoint:    ${mcpUrl}`,
				`Connection:      ${lastError ? `error — ${lastError}` : "connected"}`,
				`Auth mode:       ${authMode}`,
				`Token file:      ${authFilePath()}`,
				`Tools exposed:   ${toolCount}`,
			];
			ctx.ui.notify(lines.join("\n"), "info");
		},
	});

	pi.registerCommand("pluracon-reconnect", {
		description: "Re-list Pluracon MCP tools and register new ones",
		handler: async (_args, ctx) => {
			await connectAndRegister(ctx, false);
		},
	});
}
