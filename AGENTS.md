# AGENTS.md

`mcps` is a single-binary Rust MCP & Skills hub with an embedded React/shadcn Web Panel.

## Layout

- `crates/mcps-core`: pure domain types, ChaCha20-Poly1305 crypto vault with AAD, policy engine, secret redactor.
- `crates/mcps-store`: PostgreSQL 19 persistence (`sqlx`) and embedded SQL migrations.
- `crates/mcps-auth`: human SSO (`local`, `cloudflare`, `oidc`) and two-way OAuth 2.1 (downstream agents + upstream MCP servers).
- `crates/mcps-gateway`: upstream HTTP & container `stdio` pool, SEP-2640 Skills sync/serving, approval broker, downstream `rmcp` server.
- `crates/mcps-connect`: multi-agent config importers and atomic writers (`antigravity`, `claude`, `codex`, `cursor`, `opencode`, `pi`).
- `crates/mcps-cli`: single binary entrypoint, Axum control plane API + SSE, OTLP telemetry, embedded Web Panel.
- `web`: React 19 + TypeScript + Vite + Tailwind v4 + shadcn/ui control plane (`web/DESIGN_SYSTEM.md`).
- `charts/mcps`: Helm chart for `minocorp/infra` Argo CD deployment.

## Rules

- No code comments in Rust, TypeScript, or CSS files. Keep code self-documenting.
- `foo.rs` + `foo/` module layout, never `mod.rs`.
- No `unwrap`, `expect`, `panic!`, indexing, or `println!` outside tests.
- All code, UI copy, docs, and commits in English.

## Verification

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm --dir web check && pnpm --dir web build
```
