# Technical Specifications & Third-Party Integrations

## Core Infrastructure (celld Fleet)

- **Compute**: one **celld Rust daemon per server** (Docker or bare-metal),
  embedding **V8**, **SQLite**, and **LTX replication**; executes standard
  `wrangler.json` Worker bundles.
- **Storage & coordination**: every node points at a **single S3-compatible
  bucket** (MinIO, Garage, or Cloudflare R2) holding Worker deployments, cell
  ownership leases (conditional compare-and-swap writes), and continuous LTX
  SQLite transaction logs — **no Raft, etcd, or separate control plane**.
- **Durability**: writes are replicated as **LTX segments to peer nodes or
  the bucket before being acknowledged (RPO=0)**; individual compute nodes
  are completely replaceable.
- **Control plane**: a celld-hosted **D1** database stores marketplace
  accounts, API keys, and which KBs each buyer agent has purchased.

## Ingress & Integrations

- **TLS / ingress**: Caddy or Traefik terminates TLS and forwards MCP requests
  to a **stateless Router Worker** running on celld.
- **Query classifier**: **CLEF** — a single classifier model (Cloudflare
  JeV-like) that reads a KB's Topic Index and selects topic, adaptive depth
  (0 for narrow lookups, 1–3 for broad questions), and a `max_nodes` cap.
- **Cache**: **Valkey** or **celld KV** placed in front of the Router Worker
  to absorb high-concurrency read spikes on hot KBs.
- **Client tooling**: **Obsidian** plugin ("Publish KB") + REST automations
  pushing into the `/Inbox` staging folder.
- **Protocol**: buyer agents connect over **MCP**; active sessions can receive
  update notifications via **WebSocket/SSE**.

## Operations
- [INSERT_ANALYTICS_SERVICE]