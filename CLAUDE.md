# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Scope source of truth: `docs/roadmap.md` (including its Current position — this file carries no status). Design source of truth: `DESIGN.md`. Voice: `PRODUCT.md`. Architecture detail: `docs/architecture.md` (see its "Backend feature index"). Web app detail: `docs/web-app.md`. Change history: `docs/changelog.md`.

## Project

Minerva is an open source project-management platform for schools, organized goal/milestone-first: goals link milestones, milestones carry tasks, automatic statuses are computed from progress with sticky manual overrides on top, goal progress itself is a measured value entered as dated check-ins (D24), and closing a goal freezes it as a protected record. Single-tenant: one deployment serves one school or organisation. The backend is a DDD-layered Rust Cargo workspace (`server/`: Actix-web, Diesel/Postgres, optional Redis, OpenAPI). The frontend is SvelteKit + Svelte 5 + Bits UI (`apps/web`, Bun); the two talk over HTTP behind one same-origin reverse proxy. The license will be Elastic License 2.0; `LICENSE` is a placeholder until the real text is added.

## Commands

### Full stack (Docker)

```sh
docker compose -f deploy/docker-compose.yml up --build   # start everything
docker compose -f deploy/docker-compose.yml down         # stop
```

Endpoints once running: the one public origin http://localhost:3000, where Caddy (roadmap 6.1, D7) routes `/api/*` and `/api-docs/*` to the API and everything else to the web app; the API direct on http://localhost:3010/health for debugging only (not the browser origin); Postgres localhost:5432 (user/password/db all `minerva`), Redis localhost:6379, RustFS S3 API :9000 / dashboard :9001.

There are no `.env` files (3.28 removed the mechanism): the compose file sets its own literal dev defaults, and the only environment variables in play are the ones written in the compose file itself. The server's settings (OIDC, cookies, migrations, first-admin bootstrap) come from a repo-root `minerva.toml` (copy of `minerva.example.toml`, git-ignored), which compose mounts into the API container — so that file must exist before the first `up`; `MINERVA_`-prefixed variables override it — see README.md, "Configuration".

### Frontend (`apps/web`, SvelteKit + TypeScript)

```sh
bun run dev      # Vite dev server on :5173
bun run --bun build    # production build via adapter-bun (must run under Bun) -> apps/web/build, served with `bun ./build` (PORT/HOST env vars)
bun run check    # svelte-check type checking
```

The frontend uses **Bun** as its package manager (`bun install`; lockfile is `apps/web/bun.lock`). No frontend test framework is configured yet; `bun run check` is the type gate.

### Backend (`server`, Rust Cargo workspace)

```sh
cargo build --workspace
cargo run -p interface   # Actix server on $PORT (default 8080); verify with curl localhost:8080/health
```

The `interface` crate's binary is named `minerva-server`. For a local (non-Docker) run, point `DATABASE_URL` at a running Postgres, or build it and run `./server/target/release/minerva-server --config minerva.toml`; in Docker, the container is configured by the mounted repo-root `minerva.toml` plus any compose-defined variables.

Migrations are embedded in the binary and applied at server startup (`server.run_migrations = false` in `minerva.toml`, or `MINERVA_SERVER__RUN_MIGRATIONS=false`, skips them, e.g. when a dedicated migration job owns the schema). They live in `server/migrations/`; generate a new one with the diesel CLI from `server/` with `DATABASE_URL` set: `diesel migration generate <name>`.

CI (`.github/workflows/ci.yml`) runs `cargo fmt --all -- --check`, clippy with `-D warnings`, and `cargo test --workspace` against Postgres/Redis services, plus the web `check` and `build`.

## Architecture

Monorepo: `apps/web` (SvelteKit frontend), `server` (Rust backend), `deploy` (compose + Dockerfiles), `docs`. The frontend talks to the backend over HTTP only. Full details in `docs/architecture.md`.

- `domain` — core business concepts/invariants, pure logic. No I/O and no framework dependencies; `uuid`, `chrono` and `serde` are the allowed value-type exceptions (see `server/domain/Cargo.toml`).
- `application` — use cases and orchestration. Depends only on `domain`, plus `sha2` for one-way subject hashing in rate limiting.
- `infrastructure` — adapters for Postgres (Diesel) and Redis; the S3 (`object_store`) adapter lands with roadmap 7.1.
- `interface` — Actix-web HTTP API and the composition root that wires the other crates together at startup. It is also the only crate that reads files or environment variables: typed, validated configuration lives in its `config` module (`src/config.rs`).

Rules to preserve when adding code:

- Dependencies point inward toward `domain`; only `interface` may depend on actix-web, and HTTP types never leak into the other crates.
- Redis is optional at runtime; S3 support lands with roadmap 7.1. All configuration is loaded by the `interface` crate's config module (defaults < `minerva.toml` < `DATABASE_URL`/`REDIS_URL`/`PORT` aliases < `MINERVA_*` env vars), with local-dev values in `deploy/docker-compose.yml` and the local `minerva.toml` — never hardcoded in Rust source.
- The API scales horizontally: session, rate-limit and job state live in Postgres/Redis (maintenance jobs elect one worker per tick with advisory locks), never in process memory.

## Conventions

- Every new endpoint ships its `#[utoipa::path]` annotation and its access-matrix row in the same change (roadmap 3.9 standing rule; `docs/architecture.md`, "API documentation").
- Routes are guarded by the access extractors (`ViewAccess`/`EditAccess`/`AdminAccess`/`ReopenAccess`); handlers never check roles inline (`docs/architecture.md`, "Authorization").
- Protected single-column writers: dedicated `UPDATE … RETURNING` endpoints for status/assignee/owner/override never clobber a concurrent edit of any other field; no load-modify-save (`docs/architecture.md`, "Task board transitions", "Assignees and owners").
- Paginated lists answer the D16 envelope `{items, total, limit, offset}` in the one shared default order; plain arrays only for small bounded lists (`docs/architecture.md`, "List pagination, filtering and ordering").
- No N+1: person summaries, task counts, `is_blocked` and closures resolve in one batched lookup per response or page, none for an empty page.
- Bits UI is the headless layer for every interactive primitive (D18); keep wrapper components' props stable and check the `bits-ui` skill before hand-rolling (`docs/ui-bits-migration.md`).
- Styling uses only the `--minerva-*` design tokens (`apps/web/src/lib/styles/tokens.css`, `DESIGN.md`).
- Browser API calls go through `apiRequest`/`postJson` (`apps/web/src/lib/api.ts`); consult the `minerva-api` skill before hand-writing any API call or response type, and re-run its generator when an endpoint is added or changed.
- `can(role, action)` in `src/lib/permissions.ts` is cosmetic — the server enforces every permission.
- Read-only users get zero write controls (absent from the DOM); destructive actions go through the shared ConfirmDialog (`docs/web-app.md`).
- Errors reach users as one plain-language message, never raw error codes (`docs/web-app.md`, "Interaction patterns").
- Pre-v1: no legacy/backward-compatibility code (backfills, nullable-for-old-rows columns, compatibility shims); migrations may be edited freely and the dev database is wiped on schema changes.
- No student personal information is ever stored, displayed or implied in copy — staff work data only (`PRODUCT.md`, "Capabilities and Constraints").

## Roadmap

`docs/roadmap.md` is the project checklist and the source of truth for scope. Tick an item when a change completes it, and do not build anything that is not in the roadmap — including its Future releases / Out of scope sections — without asking first. Every delivered change or scope change gets a dated row appended to `docs/changelog.md` (follow its "How to add an entry" rules; existing rows are append-only). Sub-agents live in `.claude/agents/`; for multi-layer work delegate in order backend → frontend → qa → docs → reviewer.

### Docker build notes

- Both Dockerfiles use the **repository root** as build context (the compose file lives in `deploy/`, so it sets `context: ..`). Keep `.dockerignore` (root) covering `node_modules`, `.svelte-kit`, and `server/target`.
- `server.Dockerfile` copies only Cargo manifests plus stub `src/` files before `cargo fetch` to cache dependency downloads, then copies real sources. If you add a workspace member crate, update both the manifest-copy lines and the stub-src line.
- The web image builds with adapter-bun on an `oven/bun:1.4` base image (the Bun adapter needs Bun >= 1.4 and the production build must run under Bun: `bun run --bun build`); if you change adapters, update `deploy/docker/web.Dockerfile` accordingly (it expects `build/` output runnable via `bun ./build` — note bare `bun build` is Bun's bundler command).

## Environment notes

- Host port **8080 on the dev machine is occupied by gluetun** (the user's always-on media stack: qbittorrent/sonarr/radarr/prowlarr also hold 6881, 7878, 8989, 9696). Compose therefore maps the API to host port **3010** (`3010:8080`; container-internal port stays 8080 via `PORT`). Don't bind new services to those ports.
- The browser origin is **http://localhost:3000**, published by the Caddy container (`3000:80`, `deploy/Caddyfile`); the web container itself no longer publishes a host port. The API stays on **3010** for direct debugging.

## graphify

Graphify is an **optional local tool**: the knowledge graph at `graphify-out/`
is generated locally and git-ignored, and any hooks for it belong in
`.claude/settings.local.json`, never in the committed `.claude/settings.json`.
Example hook entry (substitute your own install path):

```json
{ "type": "command", "command": "/path/to/graphify hook-guard read" }
```

When graphify is installed and `graphify-out/graph.json` exists:

Rules:
- For codebase questions, first run `graphify query "<question>"`. Use `graphify path "<A>" "<B>"` for relationships and `graphify explain "<concept>"` for focused concepts. These return a scoped subgraph, usually much smaller than GRAPH_REPORT.md or raw grep output.
- If graphify-out/wiki/index.md exists, use it for broad navigation instead of raw source browsing.
- Read graphify-out/GRAPH_REPORT.md only for broad architecture review or when query/path/explain do not surface enough context.
- After modifying code, run `graphify update .` to keep the graph current (AST-only, no API cost).
