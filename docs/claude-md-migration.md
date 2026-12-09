# CLAUDE.md slim-down map (2026-12-10)

One-off audit record: where each topic removed from the old CLAUDE.md "Project"
paragraph and the frontend mega-paragraph lives now. Facts were checked against
the code and the docs before moving; nothing was rewritten or embellished.

| Removed CLAUDE.md topic | Now lives in |
|---|---|
| Domain entity list, repository ports, Redis session alternative | `docs/architecture.md` — "Layers", "Sessions and authentication" |
| Migration inventory ("twenty-one migrations") | Dropped as transient count (the tree holds 25); `server/migrations/`, `docs/architecture.md` — "Database migrations" |
| Auth provider registry (credentials + OIDC), cookie sessions | `docs/architecture.md` — "Sessions and authentication" |
| First-admin bootstrap; admin-only role/active changes | `docs/architecture.md` — "User administration" |
| Manual status overrides (3.2) | `docs/architecture.md` — "Status overrides" |
| Status computation + goal rollup + 3.17 aggregates + `status` dropped from bodies (3.13/3.17, D19/D23) | `docs/architecture.md` — "Status computation" ("Wire format") |
| Goal↔milestone linkage (3.4) | `docs/architecture.md` — "Goal↔milestone links" |
| Task relations + derived `is_blocked` (3.6, 4.1) | `docs/architecture.md` — "Task relations" |
| Board-state transitions (3.7) | `docs/architecture.md` — "Task board transitions" |
| Assignees/owners, person summaries, `GET /api/people` (3.11) | `docs/architecture.md` — "Assignees and owners" |
| Task comments (3.12) | `docs/architecture.md` — "Task comments" |
| Progress snapshots (3.14) | `docs/architecture.md` — "Progress snapshots" |
| Dashboard API (3.15) | `docs/architecture.md` — "Dashboard API" |
| D16 envelope, filters, shared default order (3.10/3.16) | `docs/architecture.md` — "List pagination, filtering and ordering" |
| Invite & password-reset links (2.6) | `docs/architecture.md` — "Invites and password reset" |
| SSO group-to-role mapping (2.7) | `docs/architecture.md` — "SSO group mapping" |
| Rate limiter (2.8) | `docs/architecture.md` — "Sessions and authentication" ("Rate limiting") |
| Access extractors, `/debug/*` lockdown, public-route list | `docs/architecture.md` — "Authorization" |
| OpenAPI + Swagger UI | `docs/architecture.md` — "API documentation" |
| Per-feature orientation previously in the "Project" paragraph | `docs/architecture.md` — "Backend feature index" (new) |
| D24 paragraph ("3.18 shipped… 3.20 and 4.8 planned", step counts) | Behaviour: `docs/architecture.md` — "Measured goals"; status: `docs/roadmap.md` items 3.18–3.20/4.8 and the decisions log (D24) |
| Route groups, auth guard, shell, nav, error boundaries, placeholders, dev gallery | `docs/web-app.md` — "Route groups"; detail: `docs/architecture.md` — "Web app structure" |
| Admin screens (People / Invitations / SSO) | `docs/web-app.md` — "`(app)/admin`"; API rules: `docs/architecture.md` — "User administration", "SSO group mapping" |
| Task board / detail / relations / comments UI (4.1/4.2/4.6) | `docs/web-app.md` — "`(app)/tasks`"; detail: `docs/architecture.md` — "Web app structure" bullets |
| Milestone list/detail/create/edit/delete UI (4.3/4.7) | `docs/web-app.md` — "`(app)/milestones`"; detail: same |
| Goal list/detail/write path/link/delete/override UI (4.4) | `docs/web-app.md` — "`(app)/goals`"; detail: same |
| Status-override control (4.4 step 3) | `docs/web-app.md` — ui list; detail: `docs/architecture.md` — "Setting a status by hand" |
| Shared components inventory (`ui/`, `states/`, panels, shell) | `docs/web-app.md` — "Shared components" |
| Bits UI coverage, what stays custom (6.6, D18) | `docs/ui-bits-migration.md`; rule kept in CLAUDE.md "Conventions" |
| Design tokens, control-height density, wash/depth tokens | CLAUDE.md "Conventions" (rule); detail: `docs/architecture.md` — "Web app structure" (Components), `tokens.css`, `DESIGN.md` |
| `apiRequest`/`postJson`, client-IP rationale, `safeNext`, auth wording map | CLAUDE.md "Conventions" (rule); detail: `docs/architecture.md` — "Auth screens", `docs/web-app.md` |
| `(auth)` screens (login / accept-invite / reset-password) | `docs/web-app.md` — "`(auth)`"; detail: `docs/architecture.md` — "Auth screens" |
| Generation counters, optimistic rollback, one-request-in-flight, panel containment, flash Banners, dirty-form guards, aria-live, HoldMark conventions | `docs/web-app.md` — "Interaction patterns" |
| `can()` cosmetic / Read-only view-only | CLAUDE.md "Conventions"; rationale: `docs/architecture.md` — "Web app structure" (Components) |
| "No test framework is configured yet" (frontend) | Kept in CLAUDE.md "Commands" |
| License placeholder line | Kept in CLAUDE.md "Project"; also README.md — "License" |

Discrepancies found while auditing (old CLAUDE.md vs code/docs):
the migration count had drifted (25, not 21) and `docs/architecture.md`
"Measured goals" still listed the delivered 3.19 close-out under "Still
planned"; both corrected during this change.
