# Minerva Roadmap

Living checklist for the Minerva build. This is the source of truth for what is done, what is next, what is deferred, and what is out of scope. Update it whenever work lands or scope changes, and log every change in the [change log](changelog.md).

_Last updated: 2026-12-10_

---

## How to use this doc

**Status markers**

- `[x]` done and merged
- `[ ]` not started
- A `Partial:` note after an unchecked item means some of it exists; the note says what is left.

**Tags**

- `(orig #N)`: one of the 32 tasks in the original breakdown, numbered globally across milestones (so "Auth provider abstraction" is orig #7).
- `(new)`: added after the repo review on 2026-10-01.
- `(moved)`: moved from a different milestone; the note says where from.
- `(D#)`: shaped by an entry in the [Decisions log](#decisions-log).

**Rules for scope changes**

1. Anything not in this doc is not planned. If it comes up, add it here (or to Future releases / Out of scope) before any worker prompt is written for it.
2. Anything deferred must either name the milestone that will pick it up or live in [Future releases](#future-releases).
3. Each worker prompt should reference the roadmap item it completes; tick the box when it merges.

---

## Current position

| Milestone | State |
|---|---|
| M0 Foundations (new) | Done (0.1–0.7). |
| M1 Core Domain & Persistence | Done. |
| M2 Authentication & Authorization | Done (2.1–2.8). |
| M3 API Layer | 3.1–3.19 done; 3.20 plus new 3.21–3.27 open, most blocked by O1–O3. |
| M4 Frontend: Goal & Task Management | Partial: 4.1–4.4, 4.6, 4.7 done; 4.5 is now Home stage 1; 4.8–4.16 open. |
| M5 Frontend: Reporting Dashboard | Not started; 5.1–5.3 land as Home widgets (4.5, 4.14). |
| M6 Frontend: Application Shell & UX | Done (6.1–6.6). |
| M7 Infrastructure & Deployment | Partial: 7.2 done; next unfinished is 7.1. |
| M8 v1 Release Polish | Not started. |

**Next up:** resolve O1–O3 first; they block the measured-goals work.
Independent meanwhile: the task milestone writer (3.21), the preferences API (3.22) and the small milestone-detail/board items (4.9–4.11); then measured goals (3.23–3.27, 4.12–4.13).
Decisions D1 to D27 are resolved; O1 to O3 are open; see the [Decisions log](#decisions-log).

---

## Recommended execution order

Milestone numbers are kept stable for reference, but the work is not executed strictly in numeric order.

1. **M0** Foundations: migrations on startup, CI, auth characterization tests, config/docs cleanup, then the `minerva.toml` configuration system (0.7) so the auth work that follows lands on it.
2. **M2** finish: #7 provider abstraction, roles & permissions with route protection, first-admin bootstrap and closing open signup, invite/reset links, SSO group mapping, session hardening.
3. **M3** finish: non-CRUD endpoints, assignees/owners, comments, pagination, then status computation, snapshots and the dashboard API.
4. **M6** app shell, design system and auth UI. The board needs somewhere to live and login is required to use anything.
5. **M4** goal and task management UI (4.5 aside).
6. **Measured goals** (D24): 3.18 measure & check-ins, 3.19 close-out, 3.20 status engine, then the 4.8 UI — lands before 4.5 and M5, because the dashboard reports measured outcomes and closed goals are the protected record leadership reads.
7. **M5** reporting dashboard UI.
8. **M4** leftover: 4.5 "My tasks".
9. **M7** remaining infrastructure (storage, email delivery, production deployment).
10. **M8** release polish.

---

## Milestone 0: Foundations & Hygiene (new)

Goal: a fresh clone runs end to end, is tested in CI, and the docs match reality. Small items that would otherwise block or undermine later work.

- [x] **0.1 Run migrations on startup** (new): embed Diesel migrations in the server and apply them at boot (opt-out via config flag). A fresh `docker compose up` currently yields an empty schema.
- [x] **0.2 CI pipeline** (moved from M7, orig #28): build, test and lint on PRs for both `server` and `apps/web`; Postgres and Redis service containers so the skipped-without-env tests actually run.
- [x] **0.3 Auth characterization tests** (new): tests for signup/login/logout/me and the `AuthenticatedUser` extractor; a `PostgresSessionRepository` round-trip test (only Redis has one today). Written before #7 refactors this code.
- [x] **0.4 Config completeness** (new): OIDC and related variables documented in `.env.example` and passed through compose; bundled Authentik service intentionally not added (see 8.2). Superseded in part by 0.7, which moves server configuration into `minerva.toml` (the `.env` mechanism itself removed by 3.28).
- [x] **0.5 Docs drift** (new): update `CLAUDE.md` (migrations exist, routes beyond `/health`, `domain` dependency note), `docs/architecture.md` (migrations, sessions on Postgres or Redis, OIDC, same-origin deployment) and the stale "Milestone 3" comment in `main.rs`.
- [x] **0.6 Contributor-friendly tooling config** (new): `.claude/settings.json` hardcodes `/home/jordan/.local/bin/graphify`; move to `settings.local.json` or make it optional.
- [x] **0.7 Configuration system** (new, D13): typed, validated server configuration read from an optional `minerva.toml`, layered with environment overrides.
  - Precedence: built-in defaults, then `minerva.toml`, then `MINERVA_*` env overrides (`__` nesting; `DATABASE_URL`/`REDIS_URL`/`PORT` aliases); discovery `--config`/`MINERVA_CONFIG`, `./minerva.toml`, `/etc/minerva/minerva.toml`, a named missing file is an error; typed sections with real arrays, unknown keys rejected, all validation errors reported together; secrets from env or `*_file`, never in logs or `Debug` output; only bootstrap/infrastructure settings in config — runtime-managed settings (D8) stay in the database; all previous env reads moved onto it. Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#07-configuration-system)

---

## Milestone 1: Core Domain & Persistence (done)

Goal: the data model exists and can be read/written from Postgres.

- [x] **1.1 Task domain model** (orig #1): `Task`, extensible `TaskRelationType` (`#[non_exhaustive]`), link to Milestone
- [x] **1.2 Diesel schema & migrations** (orig #2): goals, milestones, goal_milestones, progress_snapshots, tasks, task_relations (plus users, sessions, user_identities under M2)
- [x] **1.3 Repository traits (ports)** (orig #3): in `application`
- [x] **1.4 Postgres repository implementations** (orig #4): Diesel-backed, with round-trip tests

Carry-over notes (tracked in later milestones, not gaps in M1):

- `Goal::compute_status_from_milestones` is wired up by 3.13 (the goal rollup runs on every recompute).
- The `TODO(application)` in `task_relation.rs` about `Blocks`/`BlockedBy` pairs is resolved by D4 (see 3.6).

---

## Milestone 2: Authentication & Authorization

Goal: users can sign in via either method; single-tenant, so no org/school switching.

- [x] **2.1 Basic auth** (orig #5): signup/login/logout/me, Argon2id, cookie sessions stored in Postgres or Redis. (Open signup was removed in 2.5.)
- [x] **2.2 OIDC/OAuth support** (orig #6): discovery, PKCE, nonce, link/create user policy, encrypted state cookie, handler tests with a fake provider. Validated against a live Authentik instance (needs a scope mapping that releases `email_verified: true`; setup docs are part of 8.2).
- [x] **2.3 Auth provider abstraction** (orig #7): a common provider contract in `application` so password and OIDC (and future providers) sit behind it without touching session handling.
  - The provider contract lives in `application` with password and OIDC implementing it; the extractor depends on the `UserRepository` port and orchestration moved into application services; `/api/auth/providers` is provider-driven; behaviour preserved under 0.3. Standing rule kept: SSO linking requires `email_verified` (pre-hijacking fix no longer a blocker, D1, D2). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#23-auth-provider-abstraction)
- [x] **2.4 Roles & permissions** (orig #8): Admin / Staff / Read-only, app-wide.
  - Role on the user, authorization in the application layer and route protection on every `/api/*` endpoint; `/debug/*` locked down to Admin (removal stays in 8.5); Admin-only Users API (list, change role, deactivate/reactivate) with the race-safe last-admin guard; OpenAPI documents the auth requirements. Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#24-roles--permissions)
- [x] **2.5 First-admin bootstrap & invite-only signup** (new, D1)
  - Bootstrap admin created from `minerva.toml` at startup (password via env or `*_file`) only when no users exist; the open `POST /api/auth/signup` endpoint removed; SSO logins keep auto-creating accounts behind `oidc.auto_create_users`, new SSO accounts getting the 2.7 Read-only fallback (D1). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#25-first-admin-bootstrap--invite-only-signup)
- [x] **2.6 Invite & password reset links** (orig #9, D2, D3): basic-auth accounts only, using one token-link mechanism.
  - One hashed, single-use, expiring token-link mechanism powers invites (create with email and role, list/revoke/re-issue, invitee sets a password) and password reset. The flow works fully without SMTP — the admin gets a copyable link; emailing is wired through the `AccountEmailSender` port, which is still only the no-op implementation until 7.3 provides a real sender. v1 reset is admin-initiated; the self-service "forgot password" endpoint lands with 7.3. Edge case designed in: an invited email signing in via SSO before accepting (D2, D3). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#26-invite--password-reset-links)
- [x] **2.7 SSO group-to-role mapping** (new, D8): mapping is configured by admins in the Admin settings UI, not env vars.
  - Group-to-role rules stored with an admin-only API (UI in 6.5); fallback role Read-only; several matches → least permissive wins; while rules exist the role is recomputed at every SSO login (IdP source of truth) and users are flagged "managed by SSO"; with no rules roles are never touched. The open questions were settled by D15 (bootstrap admin exempt via `users.sso_role_exempt`; rules win over an invite's role) (D8). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#27-sso-group-to-role-mapping)
- [x] **2.8 Session & login hardening** (new)
  - Sliding expiry (`touch_last_seen` on authenticated requests), expired-session purge in Postgres when Redis is absent, atomic Redis session `create` (MULTI/pipeline), equalised login timing via a dummy Argon2 verify, and rate limiting on login and reset/invite endpoints (Redis when present; Postgres counters or documented per-node limits when absent, since in-process counters break horizontal scaling). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#28-session--login-hardening)

---

## Milestone 3: API Layer

Goal: a documented, consistent HTTP API in front of the domain, complete enough that the frontend milestones never need backend changes mid-flight.

### Finish the resource APIs

- [x] **3.1 Goals CRUD** (orig #10, part)
- [x] **3.2 Goal and milestone status override endpoints** (orig #10, part; D12): set a manual override and clear it ("return to automatic").
  - Overrides are sticky: they hold until explicitly cleared and recomputation never overwrites them (D12). Setting or clearing fires an immediate progress snapshot (3.14) through the `StatusSnapshotTrigger` port; idempotent no-ops write nothing. No audit history in v1 (Future releases). Since 3.28 the override is the only stored state behind the response's `status_source`: the redundant stored column was dropped, the value derives from `status_override`. Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#32-goal-and-milestone-status-override-endpoints)
- [x] **3.3 Milestones CRUD** (orig #11, part)
- [x] **3.4 Goal↔Milestone linkage endpoints** (orig #11, part): link, unlink, list milestones for a goal and goals for a milestone.
- [x] **3.5 Tasks CRUD** (orig #12, part)
- [x] **3.6 Task relation endpoints** (orig #12, part; D4): create, delete, list for a task.
  - One canonical row per relationship (D4): `blocked_by` normalises on write to a `blocks` row with endpoints swapped, the other view derives on read; self-relations, duplicate pairs and direct reverse loops are rejected (longer cycle detection not in v1); a `Done` blocker no longer counts in `Task::is_blocked`. Since 3.28 reads accept only canonical rows: the migration step converting stored `blocked_by` rows and the read-time handling of them are gone. Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#36-task-relation-endpoints)
- [x] **3.7 Board-state transitions** (orig #12, part; D6): `PATCH /api/tasks/{id}/status` changing only the column. Any column to any column (no workflow restrictions in v1); a blocked task is a UI warning, not a hard stop.
- [x] **3.8 API error handling & response conventions** (orig #13): `{"error": {"code", "message"}}` envelope
- [x] **3.9 API documentation** (orig #14): OpenAPI + Swagger UI. **Standing rule:** every new endpoint ships with its `#[utoipa::path]` annotation.

### Gaps found in review (new)

- [x] **3.10 Pagination & filtering** (D16) on list endpoints, agreed before the UI depends on the current shape: `GET /api/tasks`, `GET /api/goals`, `GET /api/milestones` and the two goal↔milestone link lists answer the D16 envelope; users, invites, SSO group rules and a task's relations stay plain arrays — small and bounded.
- [x] **3.11 Assignees and owners** (D17): task assignee; goal and milestone owner (domain, migration, API). The tasks list gains an `assignee_id` filter when the assignee lands; 4.5 ("My tasks") depends on it.
  - Nullable user references for the task assignee and the goal/milestone owner with the protected-column rule (ordinary update never touches them) and single-column set writers; any active user may be named regardless of role, a deactivated user cannot be newly assigned; `PUT`/`DELETE` assignee and owner endpoints (Staff/Admin), `GET /api/people` person summaries for any signed-in role (never the email), and the tasks-list `assignee_id` filter (no owner or unassigned filter); 4.5 depends on it (D17). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#311-assignees-and-owners)
- [x] **3.12 Task comments** (D20): flat, plain-text comments on a task — optional author, trimmed body, created/updated; no threading, mentions, reactions or attachments in v1 (needed by the task detail view)
  - `TaskComment` with the D20 body rules (trimmed, 1–4000 characters), the `task_comments` table and the `TaskCommentRepository` port; only the author may edit, the author or an Admin may delete; endpoints, OpenAPI, access tests and docs (D20). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#312-task-comments)
- [x] **3.13 Status computation** (D12): Milestone status from task completion, percent complete and target dates; Goal status from its milestones (wire up `compute_status_from_milestones`).
  - The automatic status is always computed, even when an override is active, and responses expose both the effective and the computed status; a goal's rollup uses its milestones' effective statuses (D12). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#313-status-computation)
- [x] **3.14 Progress snapshots** (D5, D21): daily scheduled sweep plus an immediate snapshot whenever staff manually change a status.
  - The reshaped `progress_snapshots` table — one row per entity status: effective status plus source (`automatic`/`manual`), UTC date, reason (`daily`/`manual_change`) and milestone percent, with partial unique indexes making one `daily` row per entity per day a database invariant. The manual trigger snapshots only the changed entity; an hourly sweep under the "MNVRSNAP" Postgres advisory lock recomputes statuses and fills daily rows — idempotent, so catch-up after downtime needs no separate scheduler; it runs inside the API process (D5, D21). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#314-progress-snapshots)
- [x] **3.15 Dashboard API:** rollup counts by status, progress trend series from snapshots, timeline data (goals and milestones against target dates); flags items whose status is manually set
  - `GET /api/dashboard/summary` (per-status counts under effective status, with manual counts and the manually set items), `GET /api/dashboard/trends` (snapshot history only, bounded window — default 90 days, max 366, latest snapshot per entity per day, no carry-forward) and `GET /api/dashboard/timeline` (goals and milestones in the shared default order with optional inclusive target-date bounds), served through a dedicated `DashboardRepository` read-model port (D22). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#315-dashboard-api)
- [x] **3.16 Pagination-safe list ordering** (D16): deterministic default ordering for tasks (target date, then created date), since v1 has no manual card ordering
- [x] **3.17 Goal progress aggregates** (new, D23): add the read-time progress rollup a redesigned goals screen shows — `milestone_count`, `task_counts {total, done}` and `percent_complete` — to **every** goal response, mirroring what milestone responses already carry.
  - Every goal response carries read-time `milestone_count`, `task_counts {total, done}` and `percent_complete` summed over its linked milestones, resolved in exactly two batched lookups per response or page (none for an empty page); read-time only — not stored, not snapshotted (D21), no status-computation impact (D19), no migration (D23). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#317-goal-progress-aggregates)
- [x] **3.18 Goal measure and check-ins** (new, D24): the measured-goals data layer — domain, migration, repository, service, API — delivered over the full stack: every goal carries a required measure (numeric or yes/no) with an explicit start date and an optional cadence, dated check-ins read and write through `/api/goals/{id}/checkins`, every goal response carries `measure`, `start_date`, `checkin_cadence`, `latest_checkin` and `measured_percent`, and the optional milestone check-in reminder rides on the goal↔milestone link.
  - The measured-goals data layer over the full stack, in four steps: `GoalMeasure` (numeric or yes/no, direction derived) and `CheckinCadence` domain types, the storage migration, protected `set_measure_settings` and the `GoalCheckinRepository` port; services for measure settings and dated check-ins (newest-first pages, future dates refused, no status or snapshot side effects); the API — `POST /api/goals` requires `measure`, `PUT /api/goals/{id}/measure` with 409 `measure_has_checkins`, check-in CRUD for Staff/Admin with person-summary `entered_by` and no-existence-leak 404s; every goal response carries the measured fields with one `latest_for_goals` call per page. Step 4 added `prompts_checkin` on the goal↔milestone link (endpoint plus both link lists) and automatic `milestones.completed_at`. The Add goal panel keeps 400ing until 4.8 sends a measure (D24). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#318-goal-measure-and-check-ins)
- [x] **3.19 Goal close-out** (new, D24): closing a goal as Achieved or Not achieved and protecting the record.
  - Close-out as its own record: the `goal_closures` table (outcome, note, frozen measured value/measure/dates, delivery snapshot, reopen stamp), the Admin-only `Permission::ReopenGoal`, `GoalLock` answering 409 `goal_closed` on every goal write surface while closed, closed goals skipping recomputation and the daily snapshot sweep, and the `close`/`reopen`/`closures` endpoints with `closure` on every goal response and the `outcome` list filter; reopening requires a reason, stamps who/when/why and lifts the lock (the narrow D9 exception, D24). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#319-goal-close-out)
- [ ] **3.20 Goal status engine for measured goals** (new, D24): health status from measured values, with the delivery rollup as fallback.
  - [ ] `status_basis` on goal responses: `measured` when a check-in beyond the baseline exists, `delivery` otherwise.
  - [ ] Measured health: compare the latest value with the straight line from start value to target value at today's date, using named tunable gap thresholds (like D19's schedule-gap constants); goals use On Track / At Risk / Off Track only (no Complete; milestones keep theirs). Manual overrides (D12) still win.
  - [ ] Delivery fallback: with no measurement beyond the baseline, the D19 milestone rollup decides.
  - [ ] Overdue check-in flag from the cadence, reported alongside the status; never a status change.
  - [ ] Dashboard extensions per D22: the summary gains closed outcome counts (Achieved / Not achieved); trends gain a goal value series against the target.

### Measured goals and preferences (new, D26, D25)

- [ ] **3.21 Task milestone writer** (new): `PUT`/`DELETE /api/tasks/{id}/milestone`, Staff or Admin, a single-column write following the protected-column pattern (an ordinary update never touches the column), same validation as the other single-column writers (unknown milestone 404 `milestone_not_found`); recompute of the old and the new milestone and their linked goals per the existing recompute rules. Needed by "Link task" on the milestone detail (4.10).
- [ ] **3.22 User preferences API** (new, D25): per-user JSON preferences table plus `GET`/`PUT /api/me/preferences`, own preferences only, any signed-in role; per-key validation against a versioned schema — unknown keys and oversized values are a 400 `invalid_query`-style error naming the key. `#[utoipa::path]` annotation and access-matrix rows in the same change (standing rule from 3.9).
- [ ] **3.23 Measured goals: storage and domain** (new, D26, blocked by O3): explicit start date, `start_value`, `target_value`, unit label, closed state (`open` / `achieved` / `not_achieved`), optional closing note and closed-at on the goal. The old goal-status columns and any rollup-only fields are replaced in place per the resolution of O1/O2 — pre-v1 rule: schema changes replace in place, no backfill, the dev database is wiped.
- [ ] **3.24 Goal progress entries API** (new, D26): list entries (D16 envelope, newest first), add, edit own, delete own or any as Admin (the D20 ownership pattern); an entry carries an absolute value, a timestamp, an optional plain-text note and an optional milestone link, the author as a person summary. Entry writes touch only their own row.
- [ ] **3.25 Measured goal status** (new, D26, blocked by O1): compute the goal status per the resolved O1 rule, recomputed on the existing triggers plus progress-entry changes; manual overrides stay sticky (D12).
- [ ] **3.26 Close, reopen and clone** (new, D26): close a goal as Achieved or Not Achieved with an optional closing note (Staff or Admin); reopen Admin-only, because closed-goal data feeds reporting; cloning a closed goal creates a fresh open goal copying title, description, target, unit and owner but no entries; typed errors and 409s for invalid transitions.
- [ ] **3.27 Snapshots and dashboard follow-through** (new, D26, blocked by O1/O2): snapshots record the measured progress percent for goals and the closed outcome; the dashboard summary, trends and timeline are updated accordingly; D21's "no goal percentage" note superseded.

### Pre-v1 legacy cleanup (new)

- [x] **3.28 Remove pre-v1 legacy code** (new): one pass over the owner rule that nothing is "legacy" before v1 — no backfills, compatibility shims or one-off conversions left anywhere.
  - The stored `status_source` column is dropped from `goals` and `milestones` (original migrations edited in place, dev database wiped); responses keep the `status_source` field, derived from `status_override`, and `domain::StatusSource` is unchanged. The `progress_snapshots` source column is a different, live column.
  - Reads consider only canonical `blocks` rows: the read-time handling of stored `blocked_by` rows is gone (`blocked_task_ids`, `TaskRelation::as_seen_by`) together with the migration step that converted pre-existing rows; the write-side normalisation and the derived blocked-by view stay (D4).
  - The startup warning naming the old `OIDC_*`/`COOKIE_SECURE`/`WEB_BASE_URL`/`RUN_MIGRATIONS` variables is gone; `DATABASE_URL`, `REDIS_URL` and `PORT` stay as convenience aliases (D13).
  - The README one-off `UPDATE users SET sso_role_exempt = …` note for databases bootstrapped before the column existed is gone.
  - All `/debug/*` routes, handlers, access-matrix rows and docs mentions are gone — the `/debug` removal part of 8.5; no repository method lost its only caller.
  - The `.env` file mechanism is gone: `.env.example` deleted and the compose file no longer substitutes variables from it (its remaining `${...}` placeholder lines and the unread `S3_*` placeholders were dropped; the rustfs service stays for 7.1). Environment values reach the stack only through the compose file's own settings and the mounted `minerva.toml`; the `MINERVA_*` naming pattern is unchanged (D13). Detail: [changelog](changelog.md)

---

## Milestone 4: Frontend: Goal & Task Management

Goal: teaching staff can manage day-to-day work. Built on the M6 shell.

- [x] **4.1 Task board UI** (orig #15): Backlog / To Do / In Progress / Done, drag and drop using the status `PATCH` (3.7); cards ordered by target date then created date; blocked tasks show a warning
  - The `/tasks` board: four status columns fetched paginated with Show more, cards carrying title, due date, assignee and a neutral Blocked badge (`is_blocked` batched — one `blocked_task_ids` lookup per response or page); the Move menu and cross-column drag and drop (svelte-dnd-action — Bits UI has no drag primitive, so D18 admits a library here) share one optimistic status-`PATCH` routine with exact rollback, the blocked-task confirmation dialog, `aria-live` announcements and reduced-motion honour; drags are desktop-only and edit-role-only, keyboard users keep the Move menu. Known limitations still true: no manual card ordering (D6; Future releases) and no board filters. Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#41-task-board-ui)
- [x] **4.2 Task detail view** (orig #16): edit fields, assignee, relations, comments
  - The `/tasks/{id}` detail: read-only panels (status, assignee, milestone title, due date, blocked state, stamps; description as escaped plain text) with board cards linking in; edit-mode fields via `PUT`, status through the board's move routine and assignee through its dedicated endpoints (edit roles only); a Relations panel (grouped Blocked by/Blocks/Related to, searchable task picker, add/remove with a re-read of this task's Blocked badge) and a Comments panel (the 3.12 rules, code-point counting, contained per-panel failures, one plain-language message per failure, Read-only with zero controls). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#42-task-detail-view)
- [x] **4.3 Milestone view** (orig #17): list and detail with linked tasks and goals
  - The shared `ui/StatusMark` and `ui/HoldMark` (the Status Square & Label signature) plus `$lib/status.ts`; the read-only `/milestones` list (search + status filter kept mounted across reloads, semantic table stacking to cards, manual rows tinted, Show more) and the read-only `/milestones/{id}` detail with contained LinkedTasks/LinkedGoals panels; identical for every signed-in role. Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#43-milestone-view)
- [x] **4.4 Goals list/detail and status override UI** (new): create and edit goals, link milestones, set or clear a status override on goals AND milestones (one shared control, built here and added to the milestone detail page), show automatic vs effective status — delivered in six steps: read-only list, goal detail, the shared status-override control, add/edit goal + owner picker, link/unlink milestones, delete (goal delete added to 4.4 by owner decision, 2026-12-03; the combined create/edit + linking step split into two the same day, so the write path lands the way 4.7's did)
  - The `/goals` list and `/goals/{id}` detail in the 4.3 shape (no progress row, D21); the shared `StatusOverrideControl` mounted on both goal and milestone detail (pins a status by hand or returns it to computed, interlocked with the other writers, a milestone change silently refreshes the linked goals, D19); add/edit goal with the immediate-save owner picker (protected owner routes, D17); link/unlink milestones from the goal detail with the rollup following the response (D19); and delete behind a verified ON DELETE CASCADE gate (milestones survive unlinked, only the goal's history goes), landing `/goals` with a flash banner. Read-only users see zero write controls throughout. Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#44-goals-listdetail-and-status-override-ui)
- [ ] **4.5 Home page, stage 1: status panels and My tasks** (new, D27): fixed panels for the status rollup (absorbing 5.1's rollup counts and manually-set list) plus a My tasks panel (tasks assigned to the signed-in user via the `assignee_id` filter, not Done, shared default order), answering "what do I need to do today"; nav unchanged; Read-only sees it too.
- [x] **4.6 Add task panel** (new): an "Add task" button opens a panel sliding in from the right edge with the create-task form; Staff/Admin only
  - The shared `SidePanel` (right-edge sheet over Bits UI Dialog — no Sheet primitive, D18; refuses to close while busy) and AddTaskPanel over it: title, milestone, due date, assignee, status defaulting to Backlog and description, lazily loaded pickers, plain-language failures, dirty-discard confirm, insert at the server-order position; Staff/Admin only. Known limitation: the milestone picker fetches `limit=200` — a searchable Combobox is the later answer. Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#46-add-task-panel)
- [x] **4.7 Milestone create & edit** (new): the milestone write path, split out of 4.3 the way 4.6 was split from 4.2 (4.4's "link milestones" needs milestones that can be created) — delivered across three steps (add panel, detail-page edit + owner picker, delete)
  - Three steps: AddMilestonePanel over SidePanel (create re-reads after the server recompute and lands on `/milestones/{id}`); detail-page edit mode sending exactly title/description/target_date plus the immediate-save owner Select, with a `refreshNonce` silent re-read of the linked goals panel after a save; delete behind a verified gate (`tasks.milestone_id` ON DELETE SET NULL — tasks survive unlinked), landing `/milestones` with a flash banner. Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#47-milestone-create--edit)
- [ ] **4.8 Measured goals UI** (new, D24): the staff-facing side of measured goals, on top of 3.18–3.20.
  - [ ] Goal form: a "What will you measure?" section with the entry modes — absolute target, improve by X% relative to baseline, improve by N points/units, reduce by X%, count up from zero, yes/no — all resolving to the canonical numbers, with the resolved result shown before saving.
  - [ ] Check-in panel and value chart on the goal detail: check-ins listed newest first with edit/delete while open, the latest value against the expected straight line to target, and the overdue flag shown beside the status; UI copy states values are aggregates, never per-student.
  - [ ] Close-out dialog: Achieved / Not achieved with the optional closing note; the app may suggest closing, never auto-closes. Admin-only reopen dialog with a required reason.
  - [ ] Closed goals: every write control hidden — edit, owner, status override, link/unlink, check-ins, delete.
  - [ ] Clone goal: UI-only — the Add goal panel opens pre-filled with title, description, unit and target; start value, dates, check-ins, outcome and milestone links are not copied.
  - [ ] Milestone reminder: "Record a check-in?" prompt when a milestone carrying the reminder flag on its link becomes complete.
  - [ ] Goals list and detail: measured progress shown as the primary progress with delivery progress secondary and relabelled "delivery".
- [ ] **4.9 Link goal from the milestone detail** (new): the mirror of the goal-side link panel (4.4 step 5) on `/milestones/{id}`, with the same interlock and failure wording; promoted from Future releases; no backend work.
- [ ] **4.10 Link task and Add task from the milestone detail** (new): link an existing task to the milestone and add a new task carrying the milestone; edit roles only; depends on the task milestone writer (3.21).
- [ ] **4.11 Milestone and Assignee filters on the `/tasks` board** (new): filter the board by milestone and by assignee using the existing `milestone_id` and `assignee_id` list filters; no backend work.
- [ ] **4.12 Measured goals UI** (new, D26, blocked by O1–O3): create/edit goals with the multiple target input styles converting to the canonical form (O3) and the resolved result shown before saving; a progress entries panel (add, edit own, delete own or Admin); a close dialog with optional note; clone; Admin-only reopen; list/detail rework with the secondary delivery-progress figure per O2. Depends on the goals backend items (3.23–3.26).
- [ ] **4.13 Milestone-linked check-in nudge** (new): when a milestone completes (or on its detail page) offer an optional "Record progress on <goal>" prompt; never blocks completion; depends on the goal progress entries API (3.24).
- [ ] **4.14 Home page, stage 2: widgets** (new, D27): trend, timeline and blocked-tasks widgets; delivers 5.2 and 5.3's content as widgets; depends on stage 1 (4.5).
- [ ] **4.15 Home page, stage 3: Arrange mode** (new, D27): an Arrange mode for the Home widgets with the layout persisted through the preferences API (3.22); depends on the preferences item and stages 1–2.
- [ ] **4.16 Page restyle rollout** (new): restyle the remaining pages from the committed prototypes in `docs/design/prototypes/` (goals are already done); tokens only, no behaviour change.
  - [ ] Milestones list and detail restyled from `prototypes/milestones.html`
  - [ ] Tasks board and detail restyled from `prototypes/tasks.html`
  - [ ] Admin screens restyled from `prototypes/admin.html`
  - [ ] Home restyled from `prototypes/home.html` as each Home stage ships

---

## Milestone 5: Frontend: Reporting Dashboard

Goal: leadership and board audiences get the goal-progress view this project is built around.

- [ ] **5.1 Status rollup view** (orig #18): On Track / At Risk / Off Track / Complete counts at a glance, with manually set statuses flagged
  - Delivered as a Home widget (stage 1, item 4.5) rather than as a separate screen.
- [ ] **5.2 Progress trend charts** (orig #19): from `ProgressSnapshot` history
  - Delivered as a Home widget (stage 2, item 4.14) rather than as a separate screen.
- [ ] **5.3 Timeline view** (orig #20): goals and milestones against target dates
  - Delivered as a Home widget (stage 2, item 4.14) rather than as a separate screen.

---

## Milestone 6: Frontend: Application Shell & UX

Goal: replace the SvelteKit scaffold with a real app a non-technical user can navigate. Executed before M4.

- [x] **6.1 Same-origin browser-to-API setup** (new, D7): one public origin; a reverse proxy routes `/api/*` and `/api-docs/*` to the server and everything else to the web container. The dev compose stack gets a minimal Caddy (`deploy/Caddyfile` — a small slice of 7.4 pulled forward); `bun run dev` gets a Vite proxy of the same two paths, and the web app must never define routes under `/api` or `/api-docs`. SvelteKit server-side code calls the API over the internal URL and forwards the session cookie; `server.web_base_url` is the public origin, and the OIDC redirect URL is that origin plus `/api/auth/oidc/callback`.
- [x] **6.2 Design system baseline** (orig #23): typography, colour, light and dark; includes an accessibility and mobile baseline (new); component conventions arrive with the 6.3 components
- [x] **6.3 Navigation & app shell** (orig #22): real layout replacing the scaffold
  - 6.3a: the auth-guarded `(app)` route group — sidebar/top bar/tab bar at the one 900px breakpoint, desktop collapse and user menu, mobile user sheet, skip link and landmarks, placeholder pages. 6.3b: the shared page components (`Button`, `PageHeader`, `Banner`, `Skeleton`/`PageSkeleton`), global states (`EmptyState`, `ErrorState`, `AccessDenied`), route-error handling for both error boundaries, the `can(role, action)` helper, the pre-sign-in `BareLayout`, and the dev-only component gallery at `/dev/components` (404 outside dev). Detail: [changelog](changelog.md), [archived detail](archive/roadmap-item-detail.md#63-navigation--app-shell)
- [x] **6.4 Auth UI** (orig #21): login, accept-invite and password-reset screens, plus the OIDC option alongside password (driven by `/api/auth/providers`). No public signup screen (D1).
- [x] **6.5 Admin screens** (new): user list and role management, invite creation with copyable link (2.6), SSO group-to-role mapping (2.7), showing "managed by SSO" roles as read-only
- [x] **6.6 Migrate components to Bits UI** (new, D18): headless Bits UI components for every component that has a Bits UI primitive, styled with the `--minerva-*` tokens; custom components are kept only where no primitive exists (Input, FormAlert, Banner, PageHeader, Skeleton/PageSkeleton, the states family, Icon, shell layout and navigation) and public component props are preserved so pages do not change — audit in docs/ui-bits-migration.md

---

## Milestone 7: Infrastructure & Deployment

Goal: easy to self-host and scales horizontally.

- [ ] **7.1 Object storage integration** (orig #24): S3 trait abstraction, RustFS default, works unmodified against AWS S3, MinIO, R2
  - [ ] Attachment domain type, table and endpoints (new; nothing models attachments yet)
- [x] **7.2 Redis-backed caching** (orig #25): closed. Sessions are done (Redis or Postgres, see 2.1). Query caching is not needed for v1 and moved to Future releases (D11). Redis also backs rate limiting (2.8).
- [ ] **7.3 Email delivery** (orig #26): swappable SMTP/provider abstraction used to send invite and reset links. Optional: the app works fully without SMTP (D3). Status-change alerts are a later addition on top of the same abstraction.
  - [ ] Implement the `AccountEmailSender` port over the SMTP/provider abstraction — the 2.6 flows already call it; today only the no-op implementation exists, so links are returned to the caller instead of emailed
  - [ ] Public, rate-limited "forgot password" request endpoint: issues the same reset token for a password account and always answers 204 without revealing whether the email exists. Reuse the 2.8 limiter with a new per-client-IP policy (one policy constant plus one handler check — no new plumbing)
- [ ] **7.4 Production Docker Compose / Helm chart** (orig #27): beyond the dev compose file; includes a reference Caddy service doing same-origin routing (6.1) that starts from the dev `deploy/Caddyfile`, `server.cookie_secure = true` guidance, and an example of mounting `minerva.toml` (Swarm config / Kubernetes ConfigMap) with secrets via env or `*_file`. The reference Caddy config must forward the real client address (e.g. `X-Forwarded-For`) and `rate_limit.client_ip_header` must be set to match it, or every user shares the proxy's IP for rate limiting
- [ ] ~~CI pipeline~~ (orig #28): moved to **0.2**
- [ ] **7.5 Backup & restore documentation** (new): Postgres and object storage, for self-hosters

---

## Milestone 8: v1 Release Polish

Goal: ship it.

- [ ] **8.1 Elastic License 2.0 text finalised** (orig #29): replace the `LICENSE` placeholder
- [ ] **8.2 Onboarding / first-run setup flow** (orig #30): minimise config friction (`minerva.toml`, bootstrap admin, SMTP, S3, Redis, OIDC), including guided Authentik and generic OIDC setup docs
- [ ] **8.3 Seed / demo data script** (orig #31): for evaluators and school IT staff
- [ ] **8.4 Test coverage targets** (orig #32): decide what "enough" looks like per layer
- [ ] **8.5 Security review pass** (new): cookie flags in production, CSRF posture (SameSite=Lax plus JSON-only endpoints, same-origin), rate limits, dependency audit; removal of all `/debug` code (done — 3.28)

---

## Future releases

Good ideas that are deliberately **not** in v1. Nothing here is planned work until it is moved into a milestone. Add new ideas as they come up.

- **Activity / audit history** (deferred from D9): who changed a status, override, assignment or role, and when
- **Export / printable reports** (deferred from D10): PDF or CSV board packs from the dashboard
- **Query caching** (deferred from D11): revisit only if profiling shows a real need
- **Manual card ordering within board columns** (from D6): needs a rank column; v1 sorts by target date then created date
- **Web UI as a standalone executable** (from D14): at the UI stage, investigate whether Bun (for example `bun build --compile`) can package the SvelteKit UI as a single executable. The UI stays a separate service from the API either way.
- **Configurable CORS allowlist** (`CORS_ALLOWED_ORIGINS`) for alternate frontends on other origins (from D7)
- **Planned check-in dates and non-linear expected curves for lumpy goals** (from D24): v1 straight-lines the expected value and flags overdue only from the cadence
- **Structured not-achieved reason tags** (from D24): v1 keeps the closing note free-text
- **Report generation for school leadership (Principal, board)** (from D24): a goal outcome report built on measured values, closing notes and reopen reasons, which would show "no note recorded" where a note is absent — builds on D10's deferred export
- **Academic calendar (terms/semesters)** (from D24): centrally managed term start and end dates that date pickers, headings and dashboard labels can reference; decide before M5 designs the dashboard
- **bits-ui 2.19.5 server-driven Combobox keyboard commit** (from the 4.2/4.4 test notes, recorded in docs/ui-bits-migration.md): once an async response swaps the options the highlight sits on the disconnected first row, so plain Enter commits nothing; Home+Enter or click works. Fix when a bits-ui release resolves it
- **Considered, not planned** (owner-reviewed, may return with a concrete need): bottom-sheet Add task panel on mobile; per-row action menus on the admin tables; role picker inside the role-change confirm dialog

---

## Decisions log

All planning decisions so far. Record new decisions here with their outcome.

| ID | Decision | Outcome |
|---|---|---|
| D1 | Signup policy | **Invite-only.** The first account (admin/owner) is created from configuration (originally specified as environment variables; see D13). SSO users simply sign in via the IdP and their account is created automatically. |
| D2 | Email verification / invites | Email is only used to send an invite link carrying an embedded token tied to that user's invite. No separate signup verification. |
| D3 | Email delivery without SMTP | If no SMTP credentials are set, an Admin can generate an invite link to share any way they like. |
| D4 | Blocks / BlockedBy consistency | **Store one canonical row** and derive the other view when reading. |
| D5 | Snapshot cadence | **Daily scheduled sweep plus an immediate snapshot** on any manual status change. |
| D6 | Board transitions | **Dedicated `PATCH /api/tasks/{id}/status`** changing only the column. |
| D7 | Browser-to-API strategy | **Same-origin** behind the reverse proxy (recommendation accepted). |
| D8 | OIDC groups to roles | **In v1.** Mapping configured by admins in the Admin settings UI. Fallback role is Read-only. If multiple groups match, the least permissive role wins. |
| D9 | Audit / activity history | **Deferred** to a future release. |
| D10 | Export / printable reports | **Deferred** to a future release. |
| D11 | Query caching | **Not in v1** (recommendation accepted); moved to Future releases. |
| D12 | Manual override semantics | **Sticky** until explicitly cleared. The automatic status is always computed and shown alongside; rollups use effective status. |
| D13 | Configuration system | **`minerva.toml`** replaces the flat `.env` approach for server settings: typed config with real arrays, and it enables running the binary directly without Docker. Layered as defaults, then file, then env overrides, so Docker users can still use env vars only. `MINERVA_` prefix with `__` nesting plus `DATABASE_URL`, `REDIS_URL` and `PORT` aliases (assumed; change if you prefer another scheme). Secrets via env or `*_file`, not the TOML. Runtime-managed settings stay in the database. |
| D14 | Frontend deployment model | **The web UI is never served from the Rust binary.** Deliberate: the server stays modular so a Swarm or Kubernetes deployment can run multiple web services separately from the rest of the infrastructure, and anyone can omit the Web UI and build their own. Packaging the UI as a single executable (for example via Bun) is investigated later at the UI stage (see Future releases). |
| D15 | SSO role recomputation | **Rules always win.** While at least one group rule exists, the role of every user who signs in via SSO is recomputed at each login from the IdP groups claim; rules always win over an invite's role (the invite is still consumed; its role is used only when no rules exist). Matching is exact, case-sensitive after trimming, with one rule per group name; the least permissive matched role wins (Read-only < Staff < Admin), and a missing or malformed groups claim — or no match — gives Read-only. The 2.5 bootstrap admin is exempt via an explicit `users.sso_role_exempt` flag set at bootstrap; as a backstop for all users, recomputation never demotes the last active administrator (skip and log a warning). Users whose role was recomputed carry `users.role_managed_by_sso = true`, and hand edits to their role are rejected (409) only while rules exist — when no rules exist, roles are never touched. `oidc.groups_claim` (default "groups") is bootstrap config in `minerva.toml`; the rules themselves are stored in Postgres. |
| D16 | List pagination & ordering | **limit/offset with a total count.** The paginated list endpoints — `GET /api/tasks`, `GET /api/goals`, `GET /api/milestones` and the two goal↔milestone link lists — take `limit` (default 50, max 200) and `offset` (≥ 0) and answer with an envelope `{items, total, limit, offset}`; `total` counts every row matching the filters, ignoring paging. A malformed or out-of-range value is a 400 `invalid_query` naming the parameter — values are never clamped — and an offset past the end is simply an empty page with the correct total. Ordering is one shared default for every list rather than client-selectable: target date ascending with undated last, then created_at, then id (roadmap 3.16) — so pages are stable without a `sort` parameter; manual card ordering would be the reason to revisit. The goal/milestone `status` filter matches the effective status (the override when set, else the automatic value; roadmap 3.2), and no filter can 404 — an unmatched filter is a 200 empty page. |
| D17 | Assignees and owners | **Assignees and owners.** One assignee per task and one owner per goal and per milestone, each a nullable user reference. Any ACTIVE user may be assigned regardless of role (assignment is not a permission); a deactivated user cannot be newly assigned, but existing assignments are left alone (no auto-unassign in v1). Set/clear go through dedicated endpoints (`PUT`/`DELETE /api/tasks/{id}/assignee`, `/api/goals/{id}/owner`, `/api/milestones/{id}/owner`; Staff or Admin); ordinary PUT never touches the column. Responses embed a person summary `{id, display_name, active}` or null (never the email). A people-picker endpoint `GET /api/people` (any signed-in role, active users only) is part of 3.11. Only `GET /api/tasks` gains a filter (`assignee_id`); no owner filter, no unassigned filter. No snapshot trigger (D5), no audit (D9). |
| D18 | Headless UI | **Bits UI for every component that has a Bits UI primitive** (amended 2026-10-16), styled with the `--minerva-*` tokens; custom components are kept only where no primitive exists — Input, FormAlert, Banner, PageHeader, Skeleton/PageSkeleton, the states family, Icon, shell layout and navigation; public component props are preserved so pages do not change. The native `<select>`s and the SSO help `<details>` are no longer exempt. |
| D19 | Status computation rules | **Milestone status from task completion, percent complete and target dates; goal rollup from effective milestone statuses.** Milestone, in order: `Complete` when every task is done (and there is at least one); `OnTrack` when no target date was set; `OffTrack` once the target date has passed without completion; otherwise compare the work done with the fraction of the start-to-target window elapsed by today (clamped to 0..1, a target no later than the start counts as fully expected) — a gap below `SCHEDULE_GAP_AT_RISK` (0.20) stays On Track, below `SCHEDULE_GAP_OFF_TRACK` (0.40) is At Risk, at or beyond it Off Track; both thresholds are named tunable constants in the domain. The milestone's start date is its creation date (no dedicated start field in v1), and "today" is UTC in v1. Goal rollup: no milestones On Track; all complete Complete; otherwise over the incomplete milestones, Off Track when the off-track ones are half of them or more, else At Risk when any incomplete one is at risk or off track, else On Track — always on effective statuses (manual overrides included). The automatic status is computed by the server only and is no longer client-writable; clients set or clear a manual override (D12) instead. |
| D20 | Task comments | **Task comments.** Flat, plain-text comments on a task. A comment belongs to one task (deleted with it) and has an optional author — a nullable user reference with ON DELETE SET NULL, like D17 — a plain-text body (trimmed, 1–4000 characters; no markdown or HTML in v1, the UI shows it as text with line breaks kept), `created_at` and `updated_at` (equal until edited). No threading, mentions, reactions or attachments (attachments are 7.1). Any Staff or Admin may comment on any task (commenting is EditContent; no per-task permissions); every signed-in role may read. Only the author may edit a comment; the author or an Admin may delete it (ownership rules live in `application::authz`). Editing replaces the body in place — no edit history (D9) — and re-submitting the same body is an idempotent no-op that leaves `updated_at` alone. Delete is a hard delete. Lists are D16-paginated but ordered oldest first (created_at, id) — a thread reads top to bottom — with no filters. Responses embed the author as a person summary or null (D17). Commenting does not touch the task (not its updated_at, not its status) and fires no snapshot trigger (D5). |
| D21 | Progress snapshots | **Progress snapshots.** A snapshot records ONE goal's or milestone's effective status (D12), its status source (automatic/manual), the UTC date and a reason (`daily` or `manual_change`), plus the milestone's percent complete where the table carries one; no per-task-edit snapshots and no goal percentage. Manual changes: one snapshot of the changed entity only, fired by the StatusSnapshotTrigger after a successful override set/clear (idempotent no-ops write nothing); a milestone override does NOT snapshot its linked goals — their rollup change is derived and the daily sweep records it. Daily: an hourly job per node under a Postgres advisory lock ensures every goal and milestone has a daily snapshot for the current UTC date (recomputing statuses first), idempotent via a partial unique index and ON CONFLICT DO NOTHING — so catch-up after downtime or a mid-day creation needs no separate scheduler; days are UTC like D19. History rows cascade-delete with their entity; no retention policy in v1 (about one row per entity per day). Reads belong to 3.15, which takes the latest snapshot per entity per day. |
| D22 | Dashboard API | **Dashboard API.** Three read-only endpoints under /api/dashboard, open to every signed-in role (ViewAccess), answering plain JSON documents: not paginated (small and bounded, like users and people), no caching (D11), no export (D10). They are served through a dedicated read-model port (DashboardRepository), not the entity repositories. Summary: live counts of goals and milestones by EFFECTIVE status (D12) taken from the stored statuses — all four statuses always present, zero when empty — each with how many of its items are manually set, plus the list of manually set items with their automatic status alongside, and an as_of timestamp. Trends: from snapshots only (D21), never live data; per UTC day, each entity's latest snapshot of that day; no carry-forward, so a day without snapshots is omitted, not invented; goals and milestones are separate series; each day reports counts per status, a total and a manual count, and milestone days also the average percent complete (one decimal, null when none was recorded); the window is inclusive UTC from/to dates, default the last 90 days ending today, at most 366 days, anything invalid a 400 invalid_query naming the parameter. Timeline: every goal and milestone with start date (creation date, D19), nullable target date, effective status, status source, automatic status, owner summary and, for milestones, percent complete; goals carry the ids of their linked milestones (which may lie outside a requested window); D16 default order; optional inclusive target_after/target_before that exclude undated rows (undated rows are included when no bound is given). 'Flagged as manual' means status_source plus automatic_status on items and manual counts on aggregates. |
| D23 | Goal progress aggregates | **Goal progress read aggregates.** A goal's progress is the sum of the task counts across its linked milestones, resolved at READ time and added to every goal response: `milestone_count` (u32), `task_counts {total, done}` and `percent_complete` (0–100, the domain `percent_complete` over the summed counts, 0 when it has no tasks) — mirroring the `task_counts`/`percent_complete` milestone responses already carry. A task belongs to at most one milestone and `goal_milestones` has a (goal_id, milestone_id) primary key, so a milestone shared by several goals counts in full under EACH of them and no task is ever double-counted — the shared-milestone double-count is correct, a milestone's work is progress toward every goal it belongs to. Resolved with exactly TWO lookups per response or page: `milestone_ids_for_goals`, then one `task_counts_for_milestones` over the deduplicated union of milestone ids, summed in Rust — never N+1; both lookups skipped when the page is empty or no goal links a milestone. It is **read-time only**: not stored, never written to `progress_snapshots` (so D21's "no goal percentage" in the history stands — the number is derived on every read, not recorded), and it has no effect on status computation (D19) or on any request body. No migration; the change is additive on every goal endpoint. |
| D24 | Measured goals | **Goal progress is measured externally and entered by hand.** A goal's outcome is a quantity staff measure outside the app (e.g. "Year 7 class read 1000 books by end of term 2") and record in it; task and milestone completion is *delivery*, not goal progress. **Measure (canonical storage on the goal):** unit label, start value, target value (always an absolute number), start date (explicit; defaults to the creation date) and target date. Direction (up/down) is derived from target vs start, never stored. How the target was entered in the UI is never stored either — the form may offer many entry modes (absolute target, improve by X% relative to baseline, improve by N points/units, reduce by X%, count up from zero, yes/no) and all resolve to the canonical numbers on save, with the resolved result shown before saving; a yes/no measure kind exists for non-numeric goals. Every goal defines its measure — numeric or yes/no — from creation; there is no goal without one. Goal dates stay plain dates — terms/semesters (see Future releases) will later be a lookup that fills them, so no schema change is needed then. **Check-ins:** a dated measurement of a goal — value, measured-on date, optional note, entered-by user nullable with ON DELETE SET NULL (like D17). The "Add" and "Set value" entry styles both store the resulting value. Staff may edit or delete check-ins while the goal is open (no general audit history, D9). Check-ins are aggregates only, never per-student values (the PRODUCT.md guardrail), stated in the UI copy. An optional check-in cadence on the goal (none / weekly / fortnightly / monthly / termly) drives an "overdue" flag; no list of planned check-in dates in v1. **Milestone reminder:** a boolean on the goal↔milestone link (not on the milestone) that prompts "Record a check-in?" in the UI when the milestone becomes complete; it never blocks or requires anything. **Health vs outcome:** while open, a goal has a health status — On Track / At Risk / Off Track; goals no longer use Complete (milestones still do). With at least one check-in beyond the baseline, the status compares the latest value with the straight line from start value to target value at today's date, using named tunable gap thresholds like D19's; with no measurement beyond the baseline, the status falls back to the D19 milestone rollup and the response carries `status_basis` of `measured` or `delivery`. An overdue check-in is a flag shown alongside the status, never a status change. Manual overrides (D12) still win. **Close-out:** a goal is closed explicitly by Staff or Admin as Achieved or Not achieved, with an optional closing note; the app may suggest closing (target reached, date passed) but never auto-closes. Closing freezes the final measured value and the milestone and task counts at that moment, so later reporting can compare delivery with outcome. **Closed goals are a protected record:** while a goal is closed the API refuses (409) editing its fields, creating/editing/deleting check-ins, linking/unlinking milestones, changing the owner, setting status overrides and deleting the goal. Only an Admin may reopen a closed goal — a new Admin-only permission in the role matrix; Staff cannot. Reopening clears the outcome and requires a reason. The close-out is stored as its own record and a reopen stamps it with who, when and why — a deliberate, narrowly scoped exception to D9 (it covers only closed-goal records, not a general audit log). A closed goal can be cloned: cloning is UI-only — the Add goal panel opens pre-filled with title, description, unit and target; start value, dates, check-ins, outcome and milestone links are not copied. **Amendments:** D24 amends D19 (the goal rule becomes the measured rule with a rollup fallback), D21 (check-ins are the goal's value history; the "no goal percentage in history" line is retired for goals), and D22 (the summary gains closed outcome counts; trends gain a goal value series against the target); it recontextualises D23 (the task-summed figures are delivery progress, not goal progress); and it makes the narrow D9 exception described above. |
| D25 | Per-user preferences | **Server-side per-user preferences.** UI state that should follow a person across devices (arranged Home layout first; density and others later) is stored server-side as validated per-user preferences through `GET`/`PUT /api/me/preferences` (own preferences only, any signed-in role), never localStorage, so the API stays stateless. The existing Appearance (System/Light/Dark) toggle stays in localStorage for now and is not migrated by this decision. |
| D26 | Measured goals | **Goals are measured externally and progress is entered by hand.** A goal is specific and measured outside the app (example: "Year 7 class read 1000 books by end of term 2"), not tracked by milestone or task completion. Staff enter progress manually as timestamped progress entries. The target is stored in ONE canonical form; the UI may offer many input styles but only decides how values are entered, not how they are stored or calculated. Goals carry an explicit start date. Milestone-linked check-ins are an optional reminder, never required to complete a milestone. A goal must be explicitly closed as Achieved or Not Achieved; the closing note is optional. A closed goal can be cloned but not freely reopened: reopening is Admin-only, because closed-goal data feeds reporting. Progress entries follow the D20 ownership pattern (any Staff or Admin may add; only the author edits; the author or an Admin deletes). The exact status rule, the fate of the milestone/task rollup and the canonical target form are open decisions O1 to O3 below. |
| D27 | Home page | **Dashboard and My tasks are ONE configurable page ("Home").** Built in stages: (1) fixed widget panels plus My tasks, (2) trend, timeline and blocked widgets, (3) Arrange mode with the layout persisted through the D25 preferences API. User settings live in the account menu, not a separate page. The "My tasks" nav entry is left unchanged for now. |

**Open decisions:**

- **O1 Measured goal status** — Proposal: status compares measured progress `(current - start) / (target - start)` with the fraction of the start-to-target window elapsed, using the same gap thresholds as milestones (`SCHEDULE_GAP_AT_RISK` 0.20, `SCHEDULE_GAP_OFF_TRACK` 0.40); manual overrides stay sticky (D12); once closed the goal shows Achieved / Not Achieved instead of a status; the D19 goal rollup from milestones is retired. Blocks: Measured goal status (3.25).
- **O2 Fate of the milestone/task rollup on goals** (D19 goal rollup, D23 aggregates, item 3.17) — Proposal: keep milestone/task completion as a secondary "delivery progress" figure that never feeds status, because reporting must be able to show a goal that missed even though all its milestones were completed. Blocks: the snapshots/dashboard follow-through item (3.27) and the goals UI rework (4.12).
- **O3 Canonical target form** — Proposal: the goal stores `start_value`, `target_value` (numbers) and a `unit` label; each progress entry stores an absolute value, a timestamp, an optional note and an optional milestone link; input styles such as "reach N", "increase by N", percent, x of y, yes/no and "add N since last time" are UI conversions only; decrease targets work because start is greater than target; yes/no is 0 to 1. Blocks: Measured goals storage and domain (3.23).

D19, D21 and D23 are amended by the outcome of O1/O2; do not build against them for goals until these are resolved.

---

## Out of scope for v1

Explicitly not planned. Move an item out of this list (and into a milestone) before any work starts on it.

- Multi-tenancy or per-school scoping (single deployment = single school or organisation)
- Per-project or per-goal permissions (roles are app-wide)
- SAML or other non-OIDC identity protocols (the provider abstraction in 2.3 keeps the door open)
- Real-time collaboration and live cursors
- Native mobile apps (the web UI should be responsive, see 6.2)
- Serving the web UI from the Rust server (D14): the API and the UI are always separate, independently deployable services
- Time tracking, billing and resource planning
- Sprints, epics and other developer-centric constructs (by design; see project principles)

---

## Change log

The change log lives in [docs/changelog.md](changelog.md). Every scope change or delivered item gets an entry there.
