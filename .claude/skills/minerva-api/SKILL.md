---
name: minerva-api
description: >-
  Minerva backend API reference for frontend work. Use whenever a task touches
  the API from the web app: writing fetch/apiRequest/postJson calls, typing an
  API response, building or editing a page that loads or mutates goals,
  milestones, tasks, task relations, comments, people, dashboard, users,
  invites or SSO data, or any question like "what endpoints exist", "what does
  GET /api/milestones return", "which roles may call X", "is this list
  paginated". Do not use for pure Rust backend work (server/ crate changes) —
  that has its own source of truth in docs/architecture.md.
---

# Minerva API reference

The live OpenAPI 3 document (`/api-docs/openapi.json`, Swagger UI at
`/api-docs/swagger-ui/`) is the source of truth for routes, parameters and
shapes. `references/` reformats it per resource; the index below points at
each operation. Read the matching reference file before writing or typing any
API call — do not guess shapes from memory.

## How the frontend reaches the API

- One same-origin: Caddy routes `/api/*` and `/api-docs/*` to the API, so there
  is no CORS and the session cookie is same-origin. The web app must **never**
  define routes under `/api` or `/api-docs`.
- Browser calls go through `apiRequest` / `postJson` in
  `apps/web/src/lib/api.ts` — never SvelteKit form actions or server loads for
  auth/admin mutations, so the rate limiters key on the real client IP and the
  browser (not the web container) handles `Set-Cookie`. Note: its method union
  is GET/PUT/POST/DELETE — **no PATCH**; the board-status route
  (`PATCH /api/tasks/{id}/status`) needs a widened union or a raw fetch.
- Server-side code (hooks, loads) uses `apiFetch` in
  `src/lib/server/api.ts`, which calls the internal service URL and forwards
  only the incoming request's `Cookie` header; never copy its `Set-Cookie`
  back to the browser.
- Response types are hand-written in `src/lib/server/api.ts` (no generated
  client — a roadmap constraint). Reuse those types; add new ones beside them.

## Auth and roles

- Cookie session `minerva_session`. **401** = no valid session (redirect to
  login); **403** = signed in, role lacks the permission.
- Roles on the wire: `admin`, `staff`, `read_only` (snake_case). Three access
  levels: ViewAccess (any signed-in user), EditAccess (Staff or Admin),
  AdminAccess (Admin only). The per-operation Role column below is derived from
  the OpenAPI descriptions.
- `can(role, action)` in `src/lib/permissions.ts` is **cosmetic only** — it
  hides controls; the server enforces every permission.
- Public (no session): login/logout/providers, the OIDC redirect flow, the
  invite/reset token routes (`tokens/inspect`, `accept-invite`,
  `reset-password`), `/health`, API docs.

## Cross-cutting conventions

- **Errors**: one envelope `{"error": {"code", "message"}}`. Codes:
  `bad_request`, `invalid_query`, `unauthorized`, `forbidden`, `not_found`,
  `goal_not_found`, `milestone_not_found`, `relation_not_found`,
  `comment_not_found`, `user_not_found` (all four 404s except the first),
  `user_deactivated`, `conflict`, `account_exists`, `group_rule_exists`,
  `role_managed_by_sso`, `relation_exists`, `reverse_relation_exists` (409s),
  `invalid_token`, `invalid_reference`, `self_relation` (400s),
  `rate_limited` (429), `internal_error` (500). Branch on `code`, not the
  message.
- **429** carries a `Retry-After` header in whole seconds; `apiRequest`
  surfaces it as `retryAfter`.
- **Pagination (D16)**: `{items, total, limit, offset}`. `limit` is 1–200
  (default 50), `offset` ≥ 0 (default 0); out-of-range or malformed values are
  a 400 `invalid_query` naming the parameter — never clamped. Paginated:
  `GET /api/tasks`, `/api/goals`, `/api/milestones`, both goal↔milestone link
  lists, and a task's comments. Plain arrays: users, people, invites, SSO
  group rules, task relations. Dashboard reads are single documents.
- **Ordering**: one shared default everywhere — target date ascending with
  undated rows last, then `created_at`, then id (comments: `created_at`, id).
  Not client-selectable; no `sort` parameter.
- **Filters never 404**: an unmatched filter (even an unknown `milestone_id`
  or `assignee_id`) is a 200 empty page; only unknown *path* ids 404. The
  OpenAPI doc marks the repeated `status` filter as required — a utoipa
  artifact; at runtime every list filter is optional.
- **Writes**: creates answer 201 with the entity; PUT/PATCH answer 200 with
  the updated entity; deletes mostly answer 204, except owner-clear and
  status-override-clear (200 + entity) — goal↔milestone link/unlink are 204.
  Repeating a value already stored (assignee, owner, override, link) is an
  idempotent no-op that leaves `updated_at` alone. Request DTOs ignore unknown
  fields — sending `status` in a goal/milestone body is silently dropped, not
  a 400.

## Domain gotchas for UI code

- **Status is effective**: responses report `status` (the manual override when
  set, else the automatic value) plus `status_source` (`"automatic"`/`"manual"`)
  and `automatic_status`. Status is **not client-writable** on create/update —
  set/clear it via `PUT`/`DELETE …/status-override`, which is sticky until
  cleared.
- **Milestones** also carry `task_counts` (`{done, total}`) and
  `percent_complete` (0–100; 0 with no tasks).
- **People** are person summaries `{id, display_name, active}` under
  `assignee`/`owner`/comment `author` — never an email; deactivated people
  still render, with `active: false`.
- **Task comments**: any Staff/Admin may comment (the actor becomes the
  author); only the author may edit (403 otherwise); the author or an Admin may
  delete. Body is trimmed to 1–4000 chars; listing is oldest first, paginated.
- **Blocked tasks** (`is_blocked` on task responses) are a UI warning, not an
  API refusal — blocked tasks can still be moved, edited and assigned.
- **Pickers vs admin**: `GET /api/people` (any role, active accounts only)
  feeds assignee/owner pickers; `GET /api/users` is Admin-only and includes
  deactivated accounts plus the SSO lock flag.
- **Dashboard**: `summary` = live counts by effective status plus the manually
  set items; `trends` = snapshot history only (no carry-forward — days without
  snapshots are omitted; UTC days; default last 90, max 366); `timeline` = the
  shared order with each goal's linked milestone ids, which may lie outside the
  requested target window.

## Endpoint index

<!-- BEGIN GENERATED INDEX -->

| Method | Path | Role | Purpose | Reference |
|---|---|---|---|---|
| GET | `/api/auth/{provider}/callback` | public | Redirect Callback | [auth](references/auth.md#get-api-auth-provider-callback) |
| GET | `/api/auth/{provider}/login` | public | Redirect Login | [auth](references/auth.md#get-api-auth-provider-login) |
| POST | `/api/auth/accept-invite` | public | Accept an Invite | [auth](references/auth.md#post-api-auth-accept-invite) |
| POST | `/api/auth/login` | public | Log In | [auth](references/auth.md#post-api-auth-login) |
| POST | `/api/auth/logout` | public | Log Out | [auth](references/auth.md#post-api-auth-logout) |
| GET | `/api/auth/me` | any signed-in user | Current User | [auth](references/auth.md#get-api-auth-me) |
| GET | `/api/auth/providers` | public | Auth Providers | [auth](references/auth.md#get-api-auth-providers) |
| POST | `/api/auth/reset-password` | public | Reset a Password | [auth](references/auth.md#post-api-auth-reset-password) |
| POST | `/api/auth/tokens/inspect` | public | Inspect an Account Link | [auth](references/auth.md#post-api-auth-tokens-inspect) |
| GET | `/api/dashboard/summary` | any signed-in user | Dashboard summary | [dashboard](references/dashboard.md#get-api-dashboard-summary) |
| GET | `/api/dashboard/timeline` | any signed-in user | Dashboard timeline | [dashboard](references/dashboard.md#get-api-dashboard-timeline) |
| GET | `/api/dashboard/trends` | any signed-in user | Status trend | [dashboard](references/dashboard.md#get-api-dashboard-trends) |
| GET | `/api/goals` | any signed-in user | List Goals | [goals](references/goals.md#get-api-goals) |
| POST | `/api/goals` | Staff or Admin | Create Goal | [goals](references/goals.md#post-api-goals) |
| PUT | `/api/goals/{goal_id}/milestones/{milestone_id}` | Staff or Admin | Link Goal to Milestone | [goal-milestone-links](references/goal-milestone-links.md#put-api-goals-goal-id-milestones-milestone-id) |
| DELETE | `/api/goals/{goal_id}/milestones/{milestone_id}` | Staff or Admin | Unlink Goal from Milestone | [goal-milestone-links](references/goal-milestone-links.md#delete-api-goals-goal-id-milestones-milestone-id) |
| PUT | `/api/goals/{goal_id}/milestones/{milestone_id}/checkin-prompt` | Staff or Admin | Set Milestone Check-in Reminder | [goal-milestone-links](references/goal-milestone-links.md#put-api-goals-goal-id-milestones-milestone-id-checkin-prompt) |
| GET | `/api/goals/{id}` | any signed-in user | Get Individual Goal | [goals](references/goals.md#get-api-goals-id) |
| PUT | `/api/goals/{id}` | Staff or Admin | Update Goal | [goals](references/goals.md#put-api-goals-id) |
| DELETE | `/api/goals/{id}` | Staff or Admin | Delete Goal | [goals](references/goals.md#delete-api-goals-id) |
| GET | `/api/goals/{id}/checkins` | any signed-in user | List Goal Check-ins | [goal-checkins](references/goal-checkins.md#get-api-goals-id-checkins) |
| POST | `/api/goals/{id}/checkins` | Staff or Admin | Create Goal Check-in | [goal-checkins](references/goal-checkins.md#post-api-goals-id-checkins) |
| PUT | `/api/goals/{id}/checkins/{checkin_id}` | Staff or Admin | Update Goal Check-in | [goal-checkins](references/goal-checkins.md#put-api-goals-id-checkins-checkin-id) |
| DELETE | `/api/goals/{id}/checkins/{checkin_id}` | Staff or Admin | Delete Goal Check-in | [goal-checkins](references/goal-checkins.md#delete-api-goals-id-checkins-checkin-id) |
| POST | `/api/goals/{id}/close` | Staff or Admin | Close Goal | [goals](references/goals.md#post-api-goals-id-close) |
| GET | `/api/goals/{id}/closures` | any signed-in user | List Goal Closures | [goals](references/goals.md#get-api-goals-id-closures) |
| PUT | `/api/goals/{id}/measure` | Staff or Admin | Set Goal Measure | [goals](references/goals.md#put-api-goals-id-measure) |
| GET | `/api/goals/{id}/milestones` | any signed-in user | List Goal's Milestones | [goal-milestone-links](references/goal-milestone-links.md#get-api-goals-id-milestones) |
| PUT | `/api/goals/{id}/owner` | Staff or Admin | Set Goal Owner | [goals](references/goals.md#put-api-goals-id-owner) |
| DELETE | `/api/goals/{id}/owner` | Staff or Admin | Clear Goal Owner | [goals](references/goals.md#delete-api-goals-id-owner) |
| POST | `/api/goals/{id}/reopen` | Admin | Reopen Goal | [goals](references/goals.md#post-api-goals-id-reopen) |
| PUT | `/api/goals/{id}/status-override` | Staff or Admin | Set Goal Status Override | [goals](references/goals.md#put-api-goals-id-status-override) |
| DELETE | `/api/goals/{id}/status-override` | Staff or Admin | Clear Goal Status Override | [goals](references/goals.md#delete-api-goals-id-status-override) |
| GET | `/api/invites` | Admin | List Invites | [invites](references/invites.md#get-api-invites) |
| POST | `/api/invites` | Admin | Create an Invite | [invites](references/invites.md#post-api-invites) |
| POST | `/api/invites/{id}/reissue` | Admin | Re-issue an Invite | [invites](references/invites.md#post-api-invites-id-reissue) |
| POST | `/api/invites/{id}/revoke` | Admin | Revoke an Invite | [invites](references/invites.md#post-api-invites-id-revoke) |
| GET | `/api/milestones` | any signed-in user | List all Milestones | [milestones](references/milestones.md#get-api-milestones) |
| POST | `/api/milestones` | Staff or Admin | Create Milestone | [milestones](references/milestones.md#post-api-milestones) |
| GET | `/api/milestones/{id}` | any signed-in user | Get Individual Milestone | [milestones](references/milestones.md#get-api-milestones-id) |
| PUT | `/api/milestones/{id}` | Staff or Admin | Update Milestone | [milestones](references/milestones.md#put-api-milestones-id) |
| DELETE | `/api/milestones/{id}` | Staff or Admin | Delete Milestone | [milestones](references/milestones.md#delete-api-milestones-id) |
| GET | `/api/milestones/{id}/goals` | any signed-in user | List Milestone's Goals | [goal-milestone-links](references/goal-milestone-links.md#get-api-milestones-id-goals) |
| PUT | `/api/milestones/{id}/owner` | Staff or Admin | Set Milestone Owner | [milestones](references/milestones.md#put-api-milestones-id-owner) |
| DELETE | `/api/milestones/{id}/owner` | Staff or Admin | Clear Milestone Owner | [milestones](references/milestones.md#delete-api-milestones-id-owner) |
| PUT | `/api/milestones/{id}/status-override` | Staff or Admin | Set Milestone Status Override | [milestones](references/milestones.md#put-api-milestones-id-status-override) |
| DELETE | `/api/milestones/{id}/status-override` | Staff or Admin | Clear Milestone Status Override | [milestones](references/milestones.md#delete-api-milestones-id-status-override) |
| GET | `/api/people` | any signed-in user | List People | [people](references/people.md#get-api-people) |
| GET | `/api/sso/group-rules` | Admin | List Group Rules | [sso](references/sso.md#get-api-sso-group-rules) |
| POST | `/api/sso/group-rules` | Admin | Create Group Rule | [sso](references/sso.md#post-api-sso-group-rules) |
| PUT | `/api/sso/group-rules/{id}` | Admin | Update Group Rule | [sso](references/sso.md#put-api-sso-group-rules-id) |
| DELETE | `/api/sso/group-rules/{id}` | Admin | Delete Group Rule | [sso](references/sso.md#delete-api-sso-group-rules-id) |
| GET | `/api/tasks` | any signed-in user | List Tasks | [tasks](references/tasks.md#get-api-tasks) |
| POST | `/api/tasks` | Staff or Admin | Create Task | [tasks](references/tasks.md#post-api-tasks) |
| GET | `/api/tasks/{id}` | any signed-in user | Get Task | [tasks](references/tasks.md#get-api-tasks-id) |
| PUT | `/api/tasks/{id}` | Staff or Admin | Update Task | [tasks](references/tasks.md#put-api-tasks-id) |
| DELETE | `/api/tasks/{id}` | Staff or Admin | Delete Task | [tasks](references/tasks.md#delete-api-tasks-id) |
| PUT | `/api/tasks/{id}/assignee` | Staff or Admin | Assign a Task | [tasks](references/tasks.md#put-api-tasks-id-assignee) |
| DELETE | `/api/tasks/{id}/assignee` | Staff or Admin | Clear a Task's Assignee | [tasks](references/tasks.md#delete-api-tasks-id-assignee) |
| GET | `/api/tasks/{id}/comments` | any signed-in user | List Task Comments | [task-comments](references/task-comments.md#get-api-tasks-id-comments) |
| POST | `/api/tasks/{id}/comments` | Staff or Admin | Create Task Comment | [task-comments](references/task-comments.md#post-api-tasks-id-comments) |
| PUT | `/api/tasks/{id}/comments/{comment_id}` | Staff or Admin | Update Task Comment | [task-comments](references/task-comments.md#put-api-tasks-id-comments-comment-id) |
| DELETE | `/api/tasks/{id}/comments/{comment_id}` | any signed-in user | Delete Task Comment | [task-comments](references/task-comments.md#delete-api-tasks-id-comments-comment-id) |
| GET | `/api/tasks/{id}/relations` | any signed-in user | List Task's Relations | [task-relations](references/task-relations.md#get-api-tasks-id-relations) |
| POST | `/api/tasks/{id}/relations` | Staff or Admin | Create Task Relation | [task-relations](references/task-relations.md#post-api-tasks-id-relations) |
| DELETE | `/api/tasks/{id}/relations/{relation_id}` | Staff or Admin | Delete Task Relation | [task-relations](references/task-relations.md#delete-api-tasks-id-relations-relation-id) |
| PATCH | `/api/tasks/{id}/status` | Staff or Admin | Move Task to Another Column | [tasks](references/tasks.md#patch-api-tasks-id-status) |
| GET | `/api/users` | Admin | List Users | [users](references/users.md#get-api-users) |
| POST | `/api/users/{id}/deactivate` | Admin | Deactivate a User | [users](references/users.md#post-api-users-id-deactivate) |
| POST | `/api/users/{id}/password-reset` | Admin | Create a Password Reset Link | [users](references/users.md#post-api-users-id-password-reset) |
| POST | `/api/users/{id}/reactivate` | Admin | Reactivate a User | [users](references/users.md#post-api-users-id-reactivate) |
| PUT | `/api/users/{id}/role` | Admin | Change a User's Role | [users](references/users.md#put-api-users-id-role) |
<!-- END GENERATED INDEX -->

## Keeping this current

- Regenerate after **any** endpoint add/change (new route, parameter, schema or
  description): `bun .claude/skills/minerva-api/scripts/gen-api-reference.ts`
  with the compose stack running, or pass a saved `openapi.json` path. It
  rewrites `references/*.md` and only the index between the markers above —
  hand-written prose is untouched.
- `--check` regenerates in memory and exits non-zero on drift (for a future CI
  step; not wired up yet). The generator also asserts every operation appears
  exactly once and that no `/debug/*` route leaked into the document.
