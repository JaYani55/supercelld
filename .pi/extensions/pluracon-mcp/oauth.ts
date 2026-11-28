/**
 * OAuth 2.1 client for the Pluracon Specy deployment.
 *
 * Specy uses Supabase Auth as the central OAuth 2.1 Authorization Server
 * (Authorization Code + PKCE, refresh_token renewal — no password grant).
 *
 * Discovery chain (RFC 9728 → RFC 8414):
 *   GET <worker>/.well-known/oauth-protected-resource
 *     → authorization_servers[0] (Supabase /auth/v1) [+ embedded AS metadata]
 *   GET <SUPABASE_URL>/.well-known/oauth-authorization-server/auth/v1
 *     → authorization_endpoint, token_endpoint, registration_endpoint
 */

import { createHash, randomBytes } from "node:crypto";
import { createServer, type Server } from "node:http";
import { exec } from "node:child_process";
import { homedir } from "node:os";
import { join } from "node:path";
import { readFileSync, writeFileSync, existsSync, mkdirSync, rmSync } from "node:fs";

export interface DiscoveryInfo {
	resource: string;
	authorizationServer: string;
	authorizationEndpoint: string;
	tokenEndpoint: string;
	registrationEndpoint?: string;
	scopesSupported?: string[];
}

export interface StoredAuth {
	accessToken: string;
	refreshToken?: string;
	expiresAt?: number; // epoch ms
	clientId?: string;
	obtainedAt: number;
}

/** Token file location: user-level agent dir (never inside a project). */
export function authFilePath(): string {
	const agentDir = process.env.PI_CODING_AGENT_DIR || join(homedir(), ".pi", "agent");
	return join(agentDir, "pluracon-auth.json");
}

// ── Discovery ───────────────────────────────────────────────────────────────

export async function discover(workerBase: string): Promise<DiscoveryInfo> {
	const prUrl = new URL("/.well-known/oauth-protected-resource", workerBase).toString();
	const pr = await fetchJson<any>(prUrl);

	const asBase: string | undefined = pr.authorization_servers?.[0];
	if (!asBase) {
		throw new Error("Protected-resource metadata lists no authorization server");
	}

	// Prefer embedded metadata; a string value is the AS metadata URL; otherwise
	// build the RFC 8414 well-known URL from the authorization server base.
	let as: any = pr.authorization_server_metadata;
	if (typeof as === "string") {
		as = await fetchJson<any>(as);
	} else if (!as) {
		const u = new URL(asBase);
		as = await fetchJson<any>(
			`${u.origin}/.well-known/oauth-authorization-server${u.pathname.replace(/\/$/, "")}`,
		);
	}
	if (!as.authorization_endpoint || !as.token_endpoint) {
		throw new Error("Authorization-server metadata is missing endpoint information");
	}

	return {
		resource: pr.resource ?? workerBase,
		authorizationServer: asBase,
		authorizationEndpoint: as.authorization_endpoint,
		tokenEndpoint: as.token_endpoint,
		registrationEndpoint: as.registration_endpoint,
		scopesSupported: pr.scopes_supported ?? as.scopes_supported,
	};
}

async function fetchJson<T>(url: string, init?: RequestInit): Promise<T> {
	const response = await fetch(url, { ...init, headers: { Accept: "application/json", ...init?.headers } });
	if (!response.ok) {
		throw new Error(`Request failed: ${url} → HTTP ${response.status}`);
	}
	return (await response.json()) as T;
}

// ── Token store ─────────────────────────────────────────────────────────────

let cachedAuth: StoredAuth | undefined;

function loadAuth(): StoredAuth | undefined {
	if (cachedAuth) return cachedAuth;
	const file = authFilePath();
	if (!existsSync(file)) return undefined;
	try {
		cachedAuth = JSON.parse(readFileSync(file, "utf8")) as StoredAuth;
		return cachedAuth;
	} catch {
		return undefined;
	}
}

function saveAuth(auth: StoredAuth): void {
	cachedAuth = auth;
	const file = authFilePath();
	mkdirSync(join(file, ".."), { recursive: true });
	// Tokens are credentials: never log them, persist only server-side on disk.
	writeFileSync(file, JSON.stringify(auth, null, 2), { mode: 0o600 });
}

export function clearAuth(): void {
	cachedAuth = undefined;
	try {
		rmSync(authFilePath(), { force: true });
	} catch {
		// Ignore — already gone.
	}
}

/**
 * Resolve a valid access token:
 * 1. `PLURACON_MCP_TOKEN` env var (headless / machine-account setups).
 * 2. Stored tokens, silently refreshed via the refresh_token grant.
 * Returns undefined for anonymous access (public tools only).
 */
export async function getAccessToken(discoverFn: () => Promise<DiscoveryInfo>): Promise<string | undefined> {
	const envToken = process.env.PLURACON_MCP_TOKEN;
	if (envToken) return envToken;

	const auth = loadAuth();
	if (!auth?.accessToken) return undefined;
	if (auth.expiresAt && auth.expiresAt - 60_000 <= Date.now()) {
		if (!auth.refreshToken) {
			clearAuth();
			return undefined;
		}
		try {
			const refreshed = await refreshTokens(await discoverFn(), auth);
			saveAuth(refreshed);
			return refreshed.accessToken;
		} catch {
			clearAuth();
			return undefined;
		}
	}
	return auth.accessToken;
}

async function refreshTokens(discovery: DiscoveryInfo, auth: StoredAuth): Promise<StoredAuth> {
	if (!auth.clientId) throw new Error("Stored auth has no client_id; re-run the login flow");
	const body = new URLSearchParams({
		grant_type: "refresh_token",
		refresh_token: auth.refreshToken!,
		client_id: auth.clientId,
	});
	const response = await fetch(discovery.tokenEndpoint, {
		method: "POST",
		headers: { "Content-Type": "application/x-www-form-urlencoded", Accept: "application/json" },
		body: body.toString(),
	});
	if (!response.ok) {
		throw new Error(`Token refresh failed: HTTP ${response.status}`);
	}
	return tokensFromResponse(await response.json(), auth.clientId);
}

function tokensFromResponse(payload: any, clientId: string): StoredAuth {
	return {
		accessToken: payload.access_token,
		refreshToken: payload.refresh_token,
		expiresAt: payload.expires_in ? Date.now() + payload.expires_in * 1000 : undefined,
		clientId,
		obtainedAt: Date.now(),
	};
}

// ── Interactive Authorization Code + PKCE flow ──────────────────────────────

function pkcePair(): { verifier: string; challenge: string } {
	const verifier = randomBytes(32).toString("base64url");
	const challenge = createHash("sha256").update(verifier).digest("base64url");
	return { verifier, challenge };
}

function openBrowser(url: string): void {
	const command =
		process.platform === "win32"
			? `start "" "${url}"`
			: process.platform === "darwin"
				? `open "${url}"`
				: `xdg-open "${url}"`;
	exec(command, () => {
		/* Best effort — the URL is printed to the terminal as a fallback. */
	});
}

/**
 * Run the full browser-based flow:
 * local loopback listener → discovery → dynamic client registration →
 * authorization request (PKCE S256 + state) → code exchange → token store.
 */
export async function runLoginFlow(workerBase: string, log: (message: string) => void): Promise<StoredAuth> {
	const discovery = await discover(workerBase);

	// Loopback listener first so DCR can reference the exact redirect URI.
	const codeHolder = withCallbackServer();
	const redirectUri = `http://127.0.0.1:${await codeHolder.port}/callback`;

	let clientId = "";
	if (discovery.registrationEndpoint) {
		const registered = await fetchJson<any>(discovery.registrationEndpoint, {
			method: "POST",
			headers: { "Content-Type": "application/json", Accept: "application/json" },
			body: JSON.stringify({
				client_name: "pi-pluracon-agent",
				redirect_uris: [redirectUri],
				grant_types: ["authorization_code", "refresh_token"],
				response_types: ["code"],
				token_endpoint_auth_method: "none",
				code_challenge_method: "S256",
			}),
		});
		clientId = registered.client_id;
	}
	if (!clientId) {
		codeHolder.close();
		throw new Error(
			"No dynamic client registration available. Ask the operator to register this redirect URI manually: " +
				redirectUri,
		);
	}

	const { verifier, challenge } = pkcePair();
	const state = randomBytes(16).toString("base64url");
	const authorizationUrl = new URL(discovery.authorizationEndpoint);
	authorizationUrl.searchParams.set("response_type", "code");
	authorizationUrl.searchParams.set("client_id", clientId);
	authorizationUrl.searchParams.set("redirect_uri", redirectUri);
	authorizationUrl.searchParams.set("state", state);
	authorizationUrl.searchParams.set("code_challenge", challenge);
	authorizationUrl.searchParams.set("code_challenge_method", "S256");
	if (discovery.scopesSupported?.length) {
		authorizationUrl.searchParams.set("scope", discovery.scopesSupported.join(" "));
	}

	log("Opening browser for Supabase sign-in…");
	log(authorizationUrl.toString());
	openBrowser(authorizationUrl.toString());

	const params = await codeHolder.waitForCallback(state);
	codeHolder.close();
	if (params.get("error")) {
		throw new Error(`Authorization failed: ${params.get("error")} — ${params.get("error_description") ?? ""}`);
	}
	const code = params.get("code");
	if (!code) throw new Error("Authorization callback contained no code");

	const tokenResponse = await fetch(discovery.tokenEndpoint, {
		method: "POST",
		headers: { "Content-Type": "application/x-www-form-urlencoded", Accept: "application/json" },
		body: new URLSearchParams({
			grant_type: "authorization_code",
			code,
			redirect_uri: redirectUri,
			client_id: clientId,
			code_verifier: verifier,
		}).toString(),
	});
	if (!tokenResponse.ok) {
		throw new Error(`Token exchange failed: HTTP ${tokenResponse.status}`);
	}
	const tokens = tokensFromResponse(await tokenResponse.json(), clientId);
	saveAuth(tokens);
	return tokens;
}

/** Tiny loopback HTTP server that captures exactly one OAuth callback. */
function withCallbackServer(): {
	port: Promise<number>; // Resolves once the socket is actually bound.
	waitForCallback: (expectedState: string) => Promise<URLSearchParams>;
	close: () => void;
} {
	const server: Server = createServer((request, response) => {
		const requestUrl = new URL(request.url ?? "/", "http://127.0.0.1");
		if (requestUrl.pathname !== "/callback") {
			response.writeHead(404).end();
			return;
		}
		response.writeHead(200, { "Content-Type": "text/html" });
		response.end(
			"<html><body><h3>Pluracon login complete.</h3><p>You can close this tab and return to pi.</p></body></html>",
		);
		resolveCallback(requestUrl.searchParams);
	});

	let resolveCallback!: (params: URLSearchParams) => void;
	const callbackPromise = new Promise<URLSearchParams>((resolve) => {
		resolveCallback = resolve;
	});

	const port = new Promise<number>((resolve, reject) => {
		server.once("listening", () => resolve((server.address() as { port: number }).port));
		server.once("error", reject);
	});
	server.listen(0, "127.0.0.1");

	return {
		port,
		waitForCallback: async (expectedState: string) => {
			const timeout = new Promise<never>((_, reject) =>
				setTimeout(() => reject(new Error("Login timed out after 5 minutes")), 5 * 60_000),
			);
			const params = await Promise.race([callbackPromise, timeout]);
			if (params.get("state") !== expectedState) {
				throw new Error("OAuth state mismatch — aborting (possible CSRF)");
			}
			return params;
		},
		close: () => server.close(),
	};
}
