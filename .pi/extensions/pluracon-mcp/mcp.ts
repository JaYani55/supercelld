/**
 * Minimal MCP (Model Context Protocol) client over Streamable HTTP.
 *
 * Talks JSON-RPC 2.0 to the Specy MCP endpoint (https://console.pluracon.org/mcp).
 * Implements the subset pi needs: initialize, tools/list, tools/call — plus
 * session-id tracking and RFC 9728-aware 401 handling.
 */

const PROTOCOL_VERSION = "2025-06-18";
const CLIENT_INFO = { name: "pi-pluracon-bridge", version: "1.0.0" };

/** Thrown when the server answers 401 — carries the WWW-Authenticate challenge. */
export class McpAuthError extends Error {
	readonly wwwAuthenticate?: string;
	constructor(message: string, wwwAuthenticate?: string) {
		super(message);
		this.name = "McpAuthError";
		this.wwwAuthenticate = wwwAuthenticate;
	}
}

export interface McpTool {
	name: string;
	title?: string;
	description?: string;
	inputSchema?: Record<string, unknown>;
	[key: string]: unknown;
}

interface JsonRpcResponse {
	jsonrpc?: string;
	id?: number;
	result?: { tools?: McpTool[]; content?: unknown[]; isError?: boolean; [key: string]: unknown };
	error?: { code: number; message: string; data?: unknown };
}

export type TokenProvider = () => Promise<string | undefined>;

export class McpClient {
	private sessionId?: string;
	private nextId = 1;

	constructor(
		private readonly url: string,
		private readonly getToken: TokenProvider,
	) {}

	/** Perform the initialize handshake and return the available tools. */
	async connect(): Promise<McpTool[]> {
		this.sessionId = undefined;
		await this.request("initialize", {
			protocolVersion: PROTOCOL_VERSION,
			capabilities: {},
			clientInfo: CLIENT_INFO,
		});
		// Notification: no id, server answers 202 Accepted with an empty body.
		await this.rawRequest("notifications/initialized", undefined, false);
		const result = await this.request("tools/list", {});
		return result?.tools ?? [];
	}

	/** Call a tool and return its result payload. */
	async callTool(name: string, args: Record<string, unknown>): Promise<{ content: unknown[]; isError: boolean }> {
		const result = await this.request("tools/call", { name, arguments: args });
		return {
			content: result?.content ?? [],
			isError: result?.isError === true,
		};
	}

	/** Drop the current session so the next call re-initializes. */
	reset(): void {
		this.sessionId = undefined;
	}

	private async request(method: string, params: unknown): Promise<Record<string, unknown> | undefined> {
		const response = await this.rawRequest(method, params, true);
		if (response.error) {
			throw new Error(`MCP ${method} failed: ${response.error.message}`);
		}
		return response.result as Record<string, unknown> | undefined;
	}

	private async rawRequest(method: string, params: unknown, expectResponse: boolean): Promise<JsonRpcResponse> {
		const id = expectResponse ? this.nextId++ : undefined;
		const body: Record<string, unknown> = { jsonrpc: "2.0", method };
		if (id !== undefined) body.id = id;
		if (params !== undefined) body.params = params;

		const headers: Record<string, string> = {
			"Content-Type": "application/json",
			// Streamable HTTP servers may answer either JSON or an SSE stream.
			Accept: "application/json, text/event-stream",
			"MCP-Protocol-Version": PROTOCOL_VERSION,
		};
		const token = await this.getToken();
		if (token) headers.Authorization = `Bearer ${token}`;
		if (this.sessionId) headers["Mcp-Session-Id"] = this.sessionId;

		const response = await fetch(this.url, { method: "POST", headers, body: JSON.stringify(body) });

		// RFC 9728 challenge — surface it so callers can trigger the OAuth flow.
		if (response.status === 401) {
			throw new McpAuthError(
				"Pluracon MCP requires authentication (401).",
				response.headers.get("www-authenticate") ?? undefined,
			);
		}
		// Expired/unknown session: retry once with a fresh session.
		if ((response.status === 404 || response.status === 400) && this.sessionId && id !== undefined) {
			this.sessionId = undefined;
			await this.connect();
			return this.rawRequest(method, params, expectResponse);
		}
		if (!response.ok) {
			throw new Error(`MCP endpoint returned HTTP ${response.status} for ${method}`);
		}

		const sessionIdHeader = response.headers.get("mcp-session-id");
		if (sessionIdHeader) this.sessionId = sessionIdHeader;

		if (!expectResponse) return {} as JsonRpcResponse;

		const contentType = response.headers.get("content-type") ?? "";
		const text = await response.text();
		if (contentType.includes("text/event-stream")) {
			return parseSseForId(text, id);
		}
		if (!text.trim()) {
			throw new Error(`MCP endpoint returned an empty response for ${method}`);
		}
		return JSON.parse(text) as JsonRpcResponse;
	}
}

/** Extract the JSON-RPC response with the matching id from an SSE payload. */
function parseSseForId(sseText: string, id: number | undefined): JsonRpcResponse {
	const events = sseText.split(/\n\n+/);
	for (const event of events) {
		const dataLines = event
			.split(/\r?\n/)
			.filter((line) => line.startsWith("data:"))
			.map((line) => line.slice(5).trim());
		if (dataLines.length === 0) continue;
		try {
			const message = JSON.parse(dataLines.join("\n")) as JsonRpcResponse;
			if (id === undefined || message.id === id) return message;
		} catch {
			// Skip keep-alive comments and partial frames.
		}
	}
	throw new Error("MCP SSE stream contained no matching response");
}
