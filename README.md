# mcps

A single-binary MCP & Skills hub with an embedded Web Panel. Register MCP servers, remote Skills (SEP-2640), and OAuth logins once, then connect Antigravity, Claude Code, Codex, Cursor, OpenCode, and `pi` through one URL (`/mcp`).

## Features

- **Single `/mcp` endpoint with automatic RBAC**: users (`admin` / `member`, groups) automatically see only the Servers and Skills they are allowed to access.
- **Two-way OAuth 2.1**: agents connect to `/mcp` with 1-click SSO consent (no manual key copy-paste), with static API key fallback (`mcps_...`) for CI, scripts, and `pi`. Upstream MCP OAuth 2.1 (RFC 9728 / 8414 / 7591 + PKCE + single-flight refresh) is managed centrally and encrypted at rest with ChaCha20-Poly1305 + AAD.
- **Human SSO**: Cloudflare Zero Trust (`Cf-Access-Jwt-Assertion` RS256 JWKS), generic OIDC, or `local` loopback mode.
- **Remote Skills (SEP-2640)**: sync Git skill repositories and upstream MCP skills with `sha256` manifests served over `io.modelcontextprotocol/skills`.
- **Rules & Approvals**: default `allow` with optional `ask` / `deny` rules, unified per-call and timed access approvals, and webhook notifications.
- **Multi-agent CLI**: `mcps connect`, `mcps import`, `mcps tools`, and `mcps call`.
- **Kubernetes ready**: stateless pod backed by PostgreSQL 19, OTLP telemetry (traces, logs, metrics), and Helm chart under `charts/mcps/`.

## Local development

```sh
docker compose up -d postgres
pnpm --dir web install
pnpm --dir web build
DATABASE_URL=postgres://mcps:mcps@127.0.0.1:5432/mcps \
  MCPS_AUTH=local \
  MCPS_MASTER_KEY=$(openssl rand -hex 32) \
  cargo run -p mcps-cli -- serve
```

## CLI

```sh
mcps serve
mcps connect https://mcps.example.com/mcp
mcps connect --only claude,antigravity --dry-run
mcps import https://mcps.example.com
mcps tools [query]
mcps call <server> <tool> [json-args]
```
