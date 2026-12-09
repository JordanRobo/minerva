# Architecture

Minerva's backend is a Rust Cargo workspace (`server/`) organized around
domain-driven design in four crates. The frontend (`apps/web`, SvelteKit)
communicates with the backend over HTTP only.

## Layers

| Crate | Kind | Responsibility | May depend on |
|---|---|---|---|
| `domain` | lib | Core business concepts and invariants (goals, milestones, ...). Pure logic, no I/O. | nothing but the `uuid`, `chrono`, `serde` value-type exceptions |
| `application` | lib | Use cases: orchestrate domain objects to fulfill a request. Transaction boundaries live here. | `domain`, plus `sha2` for one-way subject hashing in rate limiting |
| `infrastructure` | lib | Adapters for external systems: Postgres (Diesel), Redis; S3 (`object_store`) declared but not yet implemented (roadmap 7.1). Receives ready-made configuration values; reads no files or environment itself. | `domain`, `application` (ports) |
| `interface` | bin | HTTP API server (Actix-web). Routing and request/response mapping; the composition root that wires the other crates together at startup. Owns all configuration: typed, validated settings from an optional `minerva.toml` layered with environment variables (`src/config.rs`). | all of the above |

## Dependency direction

```
            interface ──────────────> application ──────> domain
                 │                          ^                ^
                 └────────> infrastructure ─┴────────────────┘
                    (implements ports/traits declared by inner layers)
```

Rules:

- Dependencies point inward, toward `domain`. `domain` itself depends on
  nothing but the three value-type crates (`uuid`, `chrono`, `serde`) — no
  I/O, no frameworks.
- Only `interface` may depend on Actix-web; HTTP types never leak into the
  other crates.
- `infrastructure` implements the storage/cache traits (ports) declared by
  the inner layers and is swapped in at startup from the composition root in
  `interface`.
- Redis is optional at runtime; S3 support lands with roadmap 7.1. All
  configuration is loaded by the `interface` crate's config module (defaults,
  then an optional `minerva.toml`, then the `DATABASE_URL`/`REDIS_URL`/`PORT`
  aliases, then `MINERVA_`-prefixed environment variables), with local-dev
  defaults provided in `deploy/docker-compose.yml` — never hardcoded in Rust
  source. The future `S3_*` settings will arrive through the same layering.

## Backend feature index

What exists and where each behaviour is specified. Roadmap items are the
scope source; "Detail" points at the section of this document that carries
the rules.

| Feature | Roadmap | Decision | Code | Detail |
|---|---|---|---|---|
| Auth providers (Argon2id password, OIDC) and cookie sessions | 2.1–2.3 | D1 | `application::auth`, `interface::redirect` | Sessions and authentication |
| First-admin bootstrap, invite-only signup | 2.5 | D1 | `application::bootstrap` | User administration |
| Invite & password-reset token links | 2.6 | D2, D3 | `application::account_links` | Invites and password reset |
| Roles, permissions and route protection (`ViewAccess`/`EditAccess`/`AdminAccess`/`ReopenAccess`) | 2.4 | — | `application::authz`, `interface/src/access.rs` | Authorization |
| SSO group-to-role mapping | 2.7 | D8, D15 | `application::sso_roles` | SSO group mapping |
| Rate limiting (fixed windows, fail-open, hashed subjects) | 2.8 | — | `application::rate_limit` | Sessions and authentication |
| Goals / milestones / tasks CRUD | 3.1, 3.3, 3.5 | — | `application::{goal,milestone,task}_service` | sections below per feature |
| Manual status overrides (sticky) | 3.2 | D12 | `application::status_override` | Status overrides |
| Automatic status computation (persisted, healed by sweeps) | 3.13 | D19 | `application::status_computation` | Status computation |
| Goal progress read aggregates (delivery rollups) | 3.17 | D23 | read-time rollups over the ports | Status computation ("Wire format") |
| Measured goals: measure, dated check-ins, cadence, milestone reminder | 3.18 | D24 | `application::{goal_measure,goal_checkins}` | Measured goals |
| Goal close-out: closure record, closed-goal write lock, close/reopen API | 3.19 | D24 | `application::{goal_closure,goal_lock}` | Measured goals |
| Progress snapshots (daily sweep + manual-change rows) | 3.14 | D5, D21 | `application::progress_snapshots` | Progress snapshots |
| Dashboard read API (summary, trends, timeline) | 3.15 | D22 | `application::dashboard`, `DashboardRepository` port | Dashboard API |
| Goal↔milestone linkage | 3.4 | — | `application::goal_milestone_links` | Goal↔milestone links |
| Task relations (one canonical row, derived `is_blocked`) | 3.6 | D4 | `application::task_relations` | Task relations |
| Board-state transitions (single-column `PATCH`) | 3.7 | D6 | `application::task_status` | Task board transitions |
| API error envelope and conventions | 3.8 | — | `interface/src/error.rs` | Authorization / API documentation |
| Pagination, filtering and shared default ordering (D16 envelope) | 3.10, 3.16 | D16 | `application::{pagination,task_list,goal_list,milestone_list}` | List pagination, filtering and ordering |
| Assignees, owners and person summaries | 3.11 | D17 | `application::assignment` | Assignees and owners |
| Task comments (flat plain-text notes, author authz) | 3.12 | D20 | `application::task_comments`, `application::authz` | Task comments |
| OpenAPI 3 + Swagger UI from code annotations | 3.9 | — | `interface/src/openapi.rs` | API documentation |
| Maintenance runner (recompute, snapshot, purge jobs under advisory locks) | 3.13, 3.14, 2.8 | — | `interface/src/maintenance.rs` | Sessions and authentication |

## Same-origin deployment

The browser sees exactly one public origin (roadmap 6.1, D7). A reverse
proxy in front of the two services routes `/api/*` and `/api-docs/*` to the
API and everything else to the web app, so the session cookie is
same-origin and no CORS is needed. The dev compose stack does this with a
minimal Caddy (`deploy/Caddyfile` — a small slice of 7.4 pulled forward);
the production reference config starts from that file, and `bun run dev`
replaces the proxy with a Vite proxy of the same two paths.

Server-side web code (hooks and load functions) still talks to the API, but
over the internal service URL, not the public origin: `apiFetch`
(`apps/web/src/lib/server/api.ts`) calls that URL and forwards only the
incoming request's `Cookie` header — SvelteKit's automatic cookie forwarding
does not apply to a foreign URL — and its `Set-Cookie` is never copied back
to the browser; sign-in and sign-out are the browser's job, calling
`/api/*` through the proxy. `server.web_base_url` is the public origin, so absolute URLs
(OIDC redirect, invite links) point at the proxy, not the API.
`rate_limit.client_ip_header` is set to the proxy's `X-Forwarded-For`
header, which the proxy sets itself, so rate limiting keys on the client's
address rather than the proxy's.

Because the proxy owns `/api/*` and `/api-docs/*` in both the dev server
and the deployment, the web app must never define routes under those paths.

## Web app structure

The web app (roadmap 6.3a/6.3b/6.4) is a SvelteKit 3 / Svelte 5 (runes)
application built with adapter-bun, served by `bun ./build`. Signed-in routes live in the `(app)`
route group; signed-out screens live in the `(auth)` route group
(invisible in URLs): `/login`, `/accept-invite` and `/reset-password`
(6.4, "Auth screens" below). The screen-by-screen detail lives in the
bullets below; [docs/web-app.md](web-app.md) is the map of it — every
route, the shared components and the recurring interaction patterns.

- **Auth guard** — `(app)/+layout.server.ts` reads `url` (so the load
  re-runs on every client navigation), resolves `locals.currentUser()`
  (6.1) and, when there is no user, 303s to `/login?next=<path+query>`.
  A 502 from an unreachable API propagates instead of looking signed out.
  `(app)/+page.server.ts` 307s `/` to `/goals`.
- **Shell** — `(app)/+layout.svelte` composes small components from
  `apps/web/src/lib/components/shell/` (Header, NavRow, TabBar, UserSheet,
  Wordmark) and a no-dependency `Icon` component keyed by name
  (`#lib/components/icons/`). One breakpoint at 900px: the shell is a
  column with only the content scrolling — a 56px ink header bar at every
  width (wordmark left, account control right), and beneath it at and
  above 900px a 48px surface nav row of text tabs; below it the same bar
  acts as the top bar and a 64px (+ safe-area) bottom tab bar takes over
  navigation. The desktop user menu is a Bits UI Popover — a disclosure,
  not a menu (`trapFocus={false}`, focus returns to the trigger on close) —
  and the mobile one is a Bits UI Dialog bottom sheet (6.6, D18). One
  `Tooltip.Provider` wraps this layout for the disabled-button tooltips on
  `/admin/people`, and the shared floating chrome (dialog overlay/card,
  tooltip bubble) is styled from tokens in `src/lib/styles/dialogs.css`.
  Sign out posts `/api/auth/logout`, then
  `goto('/login', { invalidateAll: true })`; a failed sign-out stays put
  with an inline error.
- **Navigation** — `apps/web/src/lib/nav.ts` owns the primary and admin
  item lists (href, label, icon), `roleLabel()` and `isActive()` (exact
  match or `href + '/'` prefix, so `/my-tasks` never activates Tasks). The
  single Admin entry is rendered via `{#if}` only for admins — it is
  absent from the DOM for other roles — in both the desktop nav row and
  the mobile tab bar.
- **Components** — shared components in `apps/web/src/lib/components/`:
  `ui/` (Button, Field, Input, PasswordInput, Select, Textarea, FormAlert,
  ConfirmDialog, LinkDialog, SidePanel, PageHeader, Banner, Skeleton,
  PageSkeleton, StatusMark — the Status Square & Label signature (a solid
  10×10 square in the status hue beside an ink small-caps label, never
  coloured text), HoldMark — the Alert-Hold amber "set by hand" square,
  Avatar — the 24px initials chip (a solid accent circle with on-accent
  mono initials, rendered muted when the person is deactivated),
  `states/` (StateCard, EmptyState, ErrorState, AccessDenied, RouteError),
  `board/` (BoardColumn — one task-board column: its cards, their Move
  menus and the drag zone; AddTaskPanel — the create-task form in a
  SidePanel)
  and `shell/` (the 6.3a shell components plus BareLayout — a centred card
  and the 28px wordmark, no navigation; the `(auth)` layout's frame).
  **Bits UI is the headless layer for every interactive primitive** (6.6,
  D18): Button wraps Bits UI Button, Field's label is Bits UI Label,
  PasswordInput's show/hide is Bits UI Toggle, Select is Bits UI Select,
  ConfirmDialog/LinkDialog/SidePanel/UserSheet are Bits UI Dialog
  (SidePanel is a right-edge sheet — there is no Sheet primitive, so a
  Dialog styled from the right), the desktop user
  menu is Bits UI Popover, tooltips are Bits UI Tooltip, the SSO help
  section is Bits UI Collapsible, the board's below-900px columns are Bits
  UI Tabs, each card's move menu is Bits UI DropdownMenu and the dividers
  are Bits UI Separator —
  all styled with CSS on the `--minerva-*` tokens (shared floating chrome
  in `src/lib/styles/dialogs.css`); the shared control height is one
  responsive density token `--minerva-control-h` — 44px by default (the
  touch target), 36px from the 900px breakpoint up — and the hand-set
  signature, panel depth and overlay depth are tokens too
  (`--minerva-manual-wash`, `--minerva-shadow-panel`, `--minerva-shadow-float`)
  rather than per-page `color-mix()`/`box-shadow` literals; custom components remain only where no
  primitive exists (Input, Textarea, FormAlert, Banner, PageHeader,
  Skeletons, the states family, Icon, shell layout and nav). `Button` renders an `<a>`
  when given an `href`, else a `<button type="button">`; a disabled link is
  `aria-disabled`, out of the tab order, and does not navigate. `PageHeader`
  owns a page's one `<h1>` and its document title; the state components
  render beneath it as `h2`, while route errors render their card at `h1`.
  Components never check roles themselves: pages pass an action only when
  `can(role, action)` from `src/lib/permissions.ts` allows it. That helper
  mirrors the server's `Role::allows` matrix and is **cosmetic only** —
  the server enforces every permission, so the UI only hides controls a
  role could not use.
- **Pages** — the remaining nav targets have a `PageHeader` + `EmptyState`
  placeholder (no actions). Unknown paths in the signed-in area 404 via
  the `(app)/[...unmatched]` catchall, so the error renders inside the
  shell rather than falling out to the bare frame. A dev-only component
  gallery at `/dev/components` (a 404 outside dev, absent from production
  builds) shows every shared component for visual checking.
  `(app)/admin/+layout.server.ts` 403s non-admins before any admin page
  renders.
- **Task board** — `/tasks` (roadmap 4.1) shows every task in four status
  columns (Backlog / To do / In progress / Done), fetched in parallel on
  mount (one paginated request per column, limit 50; "Show more" appends
  the next page, deduped by id and re-sorted by the shared default order);
  cards carry title, due date, assignee (deactivated marked) and a neutral
  Blocked badge while blocked and not Done. The state cascade is
  PageSkeleton / ErrorState-with-retry / EmptyState; at ≥900px the board is
  fixed-height — a `:has()` rule on the shell's content column stops the page
  scrolling vertically while the board is mounted (every other page and the
  loading/error/empty states keep normal scrolling), each column keeps its
  header sticky while its card list scrolls under it ("Show more" at the end
  of that scroll), and the four min-240px columns scroll sideways inside
  their own box when they don't fit; below 900px Bits UI Tabs (label + count
  per column) and the page scrolls as usual. Staff/Admin
  move a card to another column two ways that call the same routine: the
  card's Move menu (Bits UI DropdownMenu of the other three columns,
  rendered only for edit roles) or — at ≥900px only — dragging it onto
  another column. Drag and drop is **svelte-dnd-action** 0.9.81 (MIT, zero
  dependencies, Svelte 5) — the one interaction without a Bits UI
  primitive, so D18 admits a library there: each column's card list is one
  `dndzone` (`morphDisabled`, so the drag clone keeps the card's size instead
  of being re-pinned to its not-yet-laid-out placeholder); in-zone
  reordering is display-only, because the page snapshots all four columns on
  drag start and restores them on finalize, so a dropped card lands at its
  server-order position in the destination, never at the pointer position
  (v1 has no manual ordering); a same-column drop
  is a no-op that sends no request; the library's keyboard drag mode is
  disabled (`zoneTabIndex`/`zoneItemTabIndex` −1, `autoAriaDisabled`)
  because it would promise a reordering the server does not store — the
  Move menu is the keyboard path. The move itself is optimistic: the card
  leaves the source and enters the destination at its server-order position
  (status is not part of the shared order key, so push + re-sort lands it
  where the server would put it), both counts adjust, then
  `PATCH /api/tasks/{id}/status` (3.7); success replaces the card with the
  response body and announces it in a visually hidden `aria-live="polite"`
  region, and any move touching Done silently re-fetches the loaded columns
  at their loaded sizes (a generation counter drops stale batches) so
  blocked badges and rollups catch up; failure restores the card and both
  counts exactly — a 404 instead removes the card — with plain-language
  notices under the header. Moving a blocked task to In progress or Done
  first opens the shared ConfirmDialog ("Move anyway"); Backlog and To do
  never confirm. Visual feedback is tokens only: the dragged card gets a
  full-strength `--minerva-fg` border (`transformDraggedElement`) and each
  valid drop column carries a 4% `--minerva-fg` tint (the zone's
  `dropTargetClasses`); the library's built-in edge auto-scroll moves the
  column or the board box while dragging, so the page itself never scrolls.
  Reduced motion: FLIP reordering is off for everyone (`flipDurationMs: 0`)
  and the
  library's one CSS-based animation (the drop-settle transition on the
  clone) is stopped by base.css's global `prefers-reduced-motion` rule —
  the pointer-follow transform is direct manipulation, not animation.
  Creating a task (roadmap 4.6): an "Add task" button in the PageHeader
  actions — edit roles only; the board-wide EmptyState offers the same for
  editors — opens `board/AddTaskPanel` in the shared `ui/SidePanel`: a
  full-height right-edge sheet (width min(440px, 100vw)) on Bits UI Dialog
  with a sticky header and close button, scrolling body and sticky footer;
  while `busy` it refuses every close (Escape, overlay click, close button)
  like ConfirmDialog, and its `onClose` may return false to veto — the hook
  the discard guard uses. The form: title (required, trimmed, client cap
  200), milestone Select ("No milestone" default), optional due date,
  assignee Select ("Unassigned" plus the active people from
  `GET /api/people`), status Select (Backlog default) and a description via
  `ui/Textarea`; milestones (`limit=200`) and people fetch lazily on first
  open with in-panel loading/retry states. Client validation focuses the
  first invalid field before `POST /api/tasks`; a failure lands as one
  plain-language FormAlert with focus moved to it (the server's 400 wording,
  a stale milestone, an unknown or deactivated assignee, 429 in whole
  minutes, network, generic); while submitting the fields and Cancel are
  disabled and the panel refuses to close. A dirty form vetoes every close
  attempt through the shared ConfirmDialog ("Discard this task?"), never
  shown when pristine or after success, and the form resets on any close.
  On success the panel closes, focus returns to the trigger, and the card is
  inserted at its server-order position by the same insertion helper the
  move uses — when it would sort beyond the loaded tail of a column with
  more pages only the count bumps and Show more fetches it — announced via
  `aria-live`.
- **Task detail** — `/tasks/{id}` (roadmap 4.2, step 1) is a read-only view
  of one task. Like the board and the admin screens, the data is fetched in
  the browser on mount through `apiRequest` (not a server load), and a plain
  generation counter drops stale responses if the id changes mid-flight, so
  client-side navigation between two tasks never shows the other one's
  content. The state cascade is PageSkeleton / not-found ErrorState for both
  a 404 and a malformed id (the path decoder's 400 — no retry, a "Back to
  tasks" action) / ErrorState-with-retry for network and server errors. The
  body is two flat panels: a Details `<dl>` — status (labels shared with the
  board through `#lib/task-status`), assignee with "(deactivated)" appended,
  milestone title — an anchor to `/milestones/{id}` in view mode (a second
  fetch of `GET /api/milestones/{id}`; the link keeps the neutral "Linked
  milestone" text while the title is unknown or when that fetch fails — a
  failed read never fails the page), due date in `.fig` or "No due date",
  a neutral Blocked badge row while blocked and not Done, and created/updated
  stamps in `.fig` — and the Description as plain text (`white-space:
  pre-wrap`, escaped by Svelte so it is never parsed as HTML) or "No
  description". At ≥900px the panels are two columns (description main,
  details a fixed 320px at right); below that they stack with the details
  first — DOM order is the mobile order. Read-only sees exactly that and
  nothing more — no Edit button, and the status/assignee rows render as plain
  text instead of pickers (the server remains the enforcer). For edit roles
  (Staff/Admin) an "Edit" secondary button in the PageHeader actions opens the
  form: title (required, trimmed, client cap 200), description, milestone and
  due date, with Save (primary) and Cancel in a clear action row; client
  validation focuses the first invalid field before any request. The
  milestone options fetch lazily on first edit entry (`GET
  /api/milestones?limit=200` — known limitation: beyond 200 milestones, an
  unlinked one is not selectable) and the current milestone stays selectable
  even when it is not in the fetched page (merged with the step-1 title,
  falling back to "Linked milestone"). `PUT /api/tasks/{id}` is a full
  replacement — omitting a field clears it — and requires `status` while
  carrying no assignee field, so immediately before the PUT the page re-fetches
  `GET /api/tasks/{id}` and sends THAT response's status: saving the four form
  fields cannot revert a concurrent status change (a small race window between
  the fresh GET and the PUT remains), and a failed fresh fetch is an ordinary
  save failure — nothing is sent. On success the task is replaced, edit mode
  exits, `Saved.` is announced via `aria-live`, focus returns to the Edit
  button, and a changed milestone's title is re-fetched; a failure lands as ONE
  plain-language FormAlert with focus moved to it (the shared `#lib/task-form`
  helper the add-task panel uses: 400 verbatim, a stale milestone "That
  milestone no longer exists.", 429 in whole minutes, network, generic) and a
  404 adds a "Back to tasks" link. While saving the fields and Cancel are
  disabled and the page refuses in-app navigation; a dirty form vetoes Cancel
  and in-app navigation (the `beforeNavigate` guard continues to the intended
  destination after confirm) through the shared ConfirmDialog ("Discard your
  changes?"), never shown when pristine or after a save; while a form is dirty,
  a full-page leave (reload or closing the tab) raises the browser's own
  leave-site prompt through SvelteKit's `beforeNavigate` type `'leave'`.
  View mode carries two immediate-save pickers for edit roles:
  the status Select runs the board's move routine (the shared `#lib/task-move`
  helpers — optimistic `PATCH /api/tasks/{id}/status` with exact rollback, the
  blocked-task ConfirmDialog in the board's exact wording, a 404 dropping to
  the not-found state, `Moved to <column>.` announced and a re-fetch so
  `is_blocked` and the stamps are fresh), and the assignee Select ("Unassigned"
  plus the active people from `GET /api/people`, fetched lazily; the
  deactivated current shown as "<name> (deactivated)") writes through the
  dedicated `PUT`/`DELETE /api/tasks/{id}/assignee` — success announces
  `Assigned to <name>.` / `Unassigned.`, and a 404/409 rolls the picker back,
  refreshes the people list and shows one plain-language notice in the
  Banner-style region under the header (`role="alert"`), not the form's
  FormAlert; one status/assignee request is in flight at a time and both
  pickers are disabled while pending. Board cards link here: the card
  title is a plain anchor (`draggable={false}`), so a click navigates while
  the Move menu and drag stay separate, and a drag never navigates.
- **Task relations** — step 3 (roadmap 4.2) adds a Relations panel
  (`src/lib/components/tasks/RelationPanel.svelte`) below the description
  (main column at ≥900px, following the description when stacked below). Its
  relations come from a SEPARATE browser fetch of
  `GET /api/tasks/{id}/relations` with its own loading/error state and its own
  generation counter — a failed relations read shows an in-panel "Couldn't load
  the relations." with a Try again button and never fails the page (the same
  containment principle as the milestone title), and navigating between two
  tasks never shows the other's rows. The list groups rows under h3 headings
  "Blocked by" / "Blocks" / "Related to" in that order (empty groups omitted),
  appending an "Other relations" group for any unknown `#[non_exhaustive]` type
  so a raw code never surfaces; each row links to `/tasks/{id}` with the
  related task's neutral status label (via `#lib/task-status`), and a
  "blocked by" row whose task is Done carries a muted "Done — no longer
  blocking." note mirroring `Task::is_blocked` so the list and the Blocked badge
  agree; empty state "No relations yet." (`TaskRelation` is a hand-written type
  in `#lib/server/api.ts`). For edit roles the panel owns the writes: an
  perspective-phrased relation-type Select ("This task blocks…" / "is blocked
  by…" / "relates to…") plus a searchable task picker — the shared
  `ui/Combobox` searching `GET /api/tasks?q=…&limit=20` (~250 ms debounce, a
  generation counter, the current task excluded from the results, each row's
  status label as its description, "No tasks match." when empty) — and an Add
  button. Adding validates a type and a task client-side (focus the first
  invalid field) then `POST /api/tasks/{id}/relations`; on success it re-fetches
  the list, resets the form, announces `Relation added.` in the page's
  `aria-live` region, and — through the page's `onrefresh` — re-reads THIS task
  with `GET /api/tasks/{id}` so the Blocked badge, `is_blocked` and the stamps
  reflect the server's fresh word (a not-Done "blocked by" raises the badge,
  removing it or moving the blocker to Done elsewhere and re-fetching clears
  it, and a "blocks" relation never changes this task's badge). Removing is one
  `DELETE` that drops the row, announces and re-reads the task. One relation
  request is in flight at a time, with the form and every remove control
  disabled while pending. All failures land as ONE plain-language message
  through a new `#lib/task-relations` helper — a FormAlert with focus for add
  failures, the page's existing under-header `role="alert"` notice for remove
  failures — covering `self_relation`, `relation_exists`,
  `reverse_relation_exists`, the two 404 cases (the related task deleted
  between pick and submit; THIS task deleted, which flips the page to its
  not-found state), 429 in whole minutes, and network/generic. Read-only sees
  the list only — the form and the remove controls are absent from the DOM
  entirely (the server remains the enforcer). Note: the panel's reset `$effect`
  keys on `taskId` alone (a second `canEdit` effect seeds the picker's default
  list) so a search-result update never re-runs the reset and wipes the
  half-filled form.
- **Task comments** — step 4 (roadmap 4.2) closes the detail view with a
  Comments panel (`src/lib/components/tasks/CommentPanel.svelte`) below the
  relations panel (main column at ≥900px, following relations when stacked
  below). The thread comes from a SEPARATE browser fetch of
  `GET /api/tasks/{id}/comments` (the D16 envelope, oldest first) with its own
  PageSkeleton-style loading and its own generation counter — a failed comments
  read shows an in-panel "Couldn't load the comments." with a Try again button
  and never fails the page (the same containment principle as the relations
  panel and the milestone title), and navigating between two tasks never shows
  the other's thread. "Show more" appends the next page, deduped by id. Each
  row renders the author as a person summary (a `null` author — the user was
  deleted — becomes "Former member", an inactive one gets " (deactivated)"
  appended), the created stamp in `.fig`, and an "edited" marker with the
  updated stamp only once `updated_at` differs from `created_at`; the body is
  plain text in `pre-wrap`, escaped by Svelte and never rendered as HTML.
  Empty thread: "No comments yet." For edit roles the panel owns the writes
  through the flat 3.12 API: an add form (`ui/Textarea` via `Field`, "Add a
  comment") validates trimmed-non-empty and at most 4000 **code points**
  (`[...t].length`, so an emoji counts as one) client-side with focus kept in
  the textarea, then `POST`; on success it appends the response only if the
  thread was fully loaded (otherwise it just bumps the total and announces
  "Comment added at the end of the thread. Show more to see it."), clears the
  form, returns focus to the textarea, and announces in the page's `aria-live`
  region. Commenting never touches the task, so the task is NOT re-fetched —
  the Updated stamp is byte-identical after add/edit/delete. Edit own swaps one
  row's body for a textarea (Save/Cancel), sends no request when the trimmed
  text is unchanged, and on success replaces the row and returns focus to that
  row's Edit control; a dirty Cancel goes through the shared ConfirmDialog.
  Delete (author or Admin) confirms through the same dialog, then drops the
  row and moves focus to the panel heading. The cosmetic `canEditComment`
  (author only) and `canDeleteComment` (author or Admin) in `permissions.ts`
  mirror `application::authz`; Read-only renders the thread with the form and
  every control absent from the DOM (the server remains the enforcer). One
  mutation is in flight at a time, disabling the form and all controls. An
  unsent draft or unsaved edit extends the page's existing dirty-navigation
  guard so in-app navigation vetoes through the same ConfirmDialog, while a
  full-page leave raises the browser's own prompt (`beforeNavigate` type
  `'leave'`). Failures land as ONE plain-language message through a shared
  `#lib/comment-form` helper — a FormAlert with focus for add/edit failures,
  the page's under-header `role="alert"` notice for delete — covering the 403
  edit/delete wordings, `comment_not_found` (drop the row, "That comment no
  longer exists."), THIS task deleted (the page's not-found state), 429 in
  whole minutes, and network/generic. The panel↔page dirty handshake is a
  `ondirty` effect plus a `discardNonce` prop the page bumps on confirmed
  discard, so the guard and the panel agree without the page reaching into
  panel state.
- **Milestone list** — roadmap 4.3 step 1 (`(app)/milestones/+page.svelte`) is a
  read-only list, identical for every signed-in role (no `can()` import). Data
  comes from a browser `GET /api/milestones?limit=50&offset=&status=&q=` through
  `apiRequest` (no server load) guarded by a generation counter, so a stale
  response is dropped when a newer one has landed. The filter bar stays mounted
  across reloads: a search `ui/Input` ("Search milestones", trimmed, client cap
  100, ~250 ms debounce) and a status `ui/Select` ("All statuses" plus the four,
  matching the EFFECTIVE status); a filter change resets to the first page. Only
  the very first load shows `PageSkeleton` — later reloads swap the results
  region under `aria-busy` so the search input never loses focus. Results are a
  semantic table (`scope="col"`, `td[data-label]`) stacking into labelled cards
  below 900px, the People-screen pattern: Milestone (plain anchor to
  `/milestones/{id}`, the detail page below; `ui/HoldMark` precedes the title when
  `status_source` is manual), Status (`ui/StatusMark`, plus "computed <Label>"
  in small slate mono when manual), Progress ("{done} of {total} tasks —
  {percent}%" in `.fig`, "No tasks yet" at zero, figures only and no progress
  bar), Target date (`.fig` or "No target date") and Owner (person label,
  " (deactivated)" appended when inactive, "No owner" when null). Manual rows
  carry the 13% alert-amber row tint. A "{total} milestones" `.fig` count line
  and a visually hidden `aria-live="polite"` announcement follow each load;
  "Show more" appends the next page deduped by id only while items < total, with
  its in-place "Couldn't load more." retry keeping loaded rows. States:
  `ErrorState` with retry on first-load failure, an in-region retry on later
  ones, `EmptyState` "No milestones yet." when unfiltered (wearing the Add
  milestone action for edit roles, see "Creating a milestone") and "No
  milestones match." with a "Clear filters" action otherwise.
- **Goal list** — roadmap 4.4 step 1 (`(app)/goals/+page.svelte`) is the
  milestone list's shape for goals: a read-only list, identical for every
  signed-in role (no `can()` import), fed by a browser
  `GET /api/goals?limit=50&offset=&status=&q=` through `apiRequest` behind a
  generation counter, with the same always-mounted filter bar (search
  `ui/Input` + effective-status `ui/Select`), first-load-only `PageSkeleton`,
  region swap under `aria-busy`, the People-screen table stacking into labelled
  cards below 900px, manual rows wearing `ui/HoldMark`, the 13% pen-blue row
  tint and a "computed <Label>" note, a "{total} goals" `.fig` count with an
  `aria-live` announcement, deduped "Show more" with in-place retry, and the
  same error/empty states ("No goals yet." — wearing the Add goal action for
  edit roles since 4.4 step 4, see "Creating and editing a goal" — / "No goals
  match." + Clear filters, the 4.3 fix-forward rule). Goal rows anchor to
  `/goals/{id}` (see Goal detail); there is no progress column
  (D21 — goals carry no percentage). A primary "Add goal" button sits in the
  PageHeader actions for edit roles (`can(role, 'edit')`; Read-only sees no
  button anywhere).
- **Goal detail** — roadmap 4.4 step 2 (`(app)/goals/[id]/+page.svelte`), the
  milestone detail's shape; editable since 4.4 step 4 for edit roles
  (`can(role, 'edit')`) — Read-only sees exactly the read-only page, no Edit
  button, no pickers, nothing editable in the DOM (see "Creating and editing a
  goal"). The goal is fetched in the browser
  (`GET /api/goals/{id}`) behind a generation counter with the same cascade —
  `PageSkeleton`, a not-found `ErrorState` for both a 404 and a malformed id
  (the path decoder's 400 — no retry, a "← Goals" action),
  `ErrorState`-with-retry otherwise, the 4.3 fix-forward rule. Two columns at
  ≥900px (description + milestones main, details a fixed 320px aside via
  `grid-template-areas`), DOM order stacked details-first below. The Details
  `<dl>` reports Status (`ui/StatusMark`; for manual goals also `ui/HoldMark`,
  the 13% pen-blue row tint and the sentence "Set by hand. The computed status
  is <Label>."), Target date (`fmtDate`), Owner (`personLabel`) and the
  created/updated stamps (`fmtStamp`, `.fig`) — and no progress row (D21). For edit roles the Status row also
  carries the shared manual-status control (see "Setting a status by hand"). The
  main column holds the description as plain text (`pre-wrap`, escaped) or "No
  description", then `goals/LinkedMilestonesPanel.svelte` over
  `GET /api/goals/{id}/milestones?limit=50` — its own fetch, its own
  loading/error/empty states and a generation counter keyed on the goal id
  alone, so a failed read shows an in-panel "Couldn't load the milestones."
  with Try again and never fails the page; count-bearing h2, rows reusing the
  milestones list's table pattern (milestone title anchoring to
  `/milestones/{id}` with `ui/HoldMark` before it when manual, `ui/StatusMark`
  plus "computed <Label>" on manual rows, figures-only progress, target date,
  owner with its deactivated mark), deduped "Show more", empty "No milestones
  linked yet." — for edit roles the panel gains link/unlink controls (see
  "Linking milestones") while Read-only keeps exactly the read-only panel, and
  there is still no `refreshNonce` (a goal's own status override never changes
  its linked milestones, so the panel cannot go stale mid-visit).
- **Creating and editing a goal** — roadmap 4.4 step 4, the goal write path
  modelled on the milestone one (4.7 steps 1–2), for edit roles only
  (`can(role, 'edit')`). A primary "Add goal" in the `/goals` PageHeader and
  the unfiltered empty state opens `goals/AddGoalPanel.svelte` over the shared
  `ui/SidePanel` — title (required, trimmed, client cap 200; the server checks
  non-blank only), description (`ui/Textarea`), optional target date, owner
  Select ("No owner" plus `GET /api/people`, lazily fetched with an in-panel
  loading/retry state); no status field (D19 — a new goal has no milestones,
  so the rollup starts it On Track). Submit sends exactly one `POST /api/goals`
  (`owner_id` only when picked) and lands on `/goals/{new id}`; failures are
  one plain-language FormAlert with focus through `#lib/goal-form.ts`; while
  submitting the panel refuses every close and a dirty form vetoes closing
  through the shared ConfirmDialog. The detail page's "Edit" opens the same
  three fields inline (heading "Edit goal"); Save is a **direct `PUT
  /api/goals/{id}` with no fresh GET beforehand** — `GoalRequest` carries
  exactly the three fields this form edits and the handler's `..existing`
  spread preserves only server-managed state (`status_override`, `owner_id`,
  `created_at`), so no stale client field exists for a fresh read to protect;
  blank description/date go out as `null`, a status is never sent (D19) and
  the owner is never part of this PUT. Success replaces the goal from the
  response (page header and document title follow), re-syncs the response's
  owner into the picker (a concurrent owner change carries through),
  announces "Saved." and returns focus to the Edit button; failure is one
  FormAlert via `goalSaveErrorMessage` (404 adds a "Back to goals" link).
  While saving the fields, Cancel and the owner picker are disabled and
  `beforeNavigate` refuses in-app navigation; a dirty form vetoes Cancel and
  navigation through the ConfirmDialog, Discard continuing the vetoed
  destination. The Owner row in view mode is an immediate-save `ui/Select` for
  edit roles (deactivated current owner merged in as "<name> (deactivated)"
  and clearable) writing `PUT`/`DELETE /api/goals/{id}/owner` with exact
  rollback; `user_not_found`/`user_deactivated` also refresh the people list,
  and one notice lands in the under-header `role="alert"` region
  (`goalOwnerErrorMessage`); a goal-gone 404 falls through to the page's
  not-found state. The step-3 `StatusOverrideControl` hides while editing and
  interlocks with the picker and Edit through its bindable `busy` (one request
  in flight at a time). Editing never touches the status override and never
  recomputes status — a goal's rollup depends only on its milestone links — so
  the Status row is byte-for-byte unchanged after a save.
- **Linking milestones** — roadmap 4.4 step 5, inside
  `goals/LinkedMilestonesPanel.svelte` for edit roles only
  (`can(role, 'edit')`; Read-only renders exactly the step-2 panel — zero new
  nodes in the DOM). An add form sits below the panel heading, above the rows:
  a searchable `ui/Combobox` "Link a milestone" (server-driven like the task
  relations picker — `GET /api/milestones?q=<typed>&limit=20`, ~250 ms
  debounce and a generation counter, trimmed query; each option's description
  is the milestone's effective status label from `#lib/status.ts`; "No
  milestones match." when empty; loading announced politely) plus a "Link"
  button. Options exclude the milestones the loaded rows already show; because
  Show more may not have loaded every link, picking one that is in fact linked
  is harmless (the `PUT` is idempotent) and announces "<title> is linked."
  Linking sends exactly one body-less
  `PUT /api/goals/{goal_id}/milestones/{milestone_id}`; on 204 the panel
  silently re-reads from offset 0 (rows stay on screen, no skeleton flash,
  stale responses dropped by the generation counter; loaded Show-more pages
  collapse back to page one), resets the form, announces "Linked <title>.",
  returns focus to the Combobox and calls `onchanged()` — the page's silent
  re-read of `GET /api/goals/{id}` that replaces the goal so the Status row
  (mark, HoldMark, tint, the "computed" sentence, the Updated stamp) follows
  the recomputed rollup (D19) without a skeleton flash; a failed re-read keeps
  the displayed goal (no error state), and a 404 there is the page's not-found
  state. Each row carries a ghost text "Unlink" button named `Unlink "<title>"`
  (≥44px), with no confirmation (it is trivially reversible by linking again):
  one `DELETE` on the same path drops the row locally, decrements the total,
  announces "Unlinked <title>.", moves focus to the panel heading (the
  comment-delete pattern) and calls `onchanged()`; unlinking the last row shows
  "No milestones linked yet." One request is in flight at a time — while a link
  or unlink is pending the form and every Unlink button are disabled and the
  bindable `busy` is true, which the page folds into the interlock that already
  holds the override control, the owner picker and Edit; the panel is
  `disabled` (visible, not hidden) while an override, owner request, edit mode
  or a save is in flight. Failures land as ONE plain-language message through
  `#lib/goal-links.ts` (`goalLinkErrorMessage`, modelled on
  `#lib/task-relations`): add failures show in a FormAlert in the add form with
  focus moved to it, unlink failures use the page's under-header
  `role="alert"` notice (the RelationPanel split); a milestone 404 says "That
  milestone no longer exists." (add: the picker is cleared; unlink: the link is
  already gone, so the row is dropped and the same sentence shown), a goal 404
  routes to `onmissing()` — the page's not-found state, no message — and
  403/429-in-whole-minutes/network/generic reuse the established wordings.
  Linking or unlinking never fires a progress snapshot (D5) and moves only the
  goal's AUTOMATIC status, so a manually pinned goal keeps its effective status
  and HoldMark while its "computed <Label>" sentence follows the new rollup.
- **Deleting a goal** — roadmap 4.4 step 6 (`DELETE /api/goals/{id}`, Staff or
  Admin), the 4.7 step-3 delete ported to goals and gated on the same kind of
  live check: the migrations pin `goal_milestones.goal_id` and
  `progress_snapshots.goal_id` `ON DELETE CASCADE`, tasks never reference goals
  at all, and the handler answers 204 (an unknown id 404 `not_found`); verified
  against the compose stack that the linked milestones survive untouched and a
  milestone shared with another goal keeps that other goal's link. UI
  (`/goals/{id}`, `can(role, 'edit')` only): a secondary "Delete goal" at the
  FOOT of the Details panel under a full-width hairline divider — nowhere near
  Edit or the status control — hidden while editing, so Read-only and edit mode
  see nothing in the DOM; `disabled` while any other writer on the page is in
  flight (save, owner pick, override, link/unlink). It opens the shared
  ConfirmDialog ("Delete this goal?" / confirm "Delete") stating the verified
  consequences — "<n> milestone(s) will stay but no longer be linked to this
  goal." from a fresh `GET /api/goals/{id}/milestones?limit=1` total read on
  open (sentence omitted at zero, falling back to "Any linked milestones will
  stay but be unlinked from this goal." when that read fails), always "Its
  progress history is deleted too. This can't be undone." The dialog refuses
  Escape/Cancel/backdrop while the DELETE is in flight and shows failures in
  its error slot through `goalDeleteErrorMessage` (`#lib/goal-form.ts`: 403
  permission wording, 429 in whole minutes, network, generic; the 404 is
  handled before the mapper). On 204 the app `goto`s `/goals` with a one-shot
  flash Banner above the PageHeader — `Deleted "<title>".` handed over through
  goto's `state` option and dropped from `history.state` at mount (the
  milestones list's mechanism, copied); a 404 means it was already gone and
  takes the same landing with "That goal no longer exists." No backend change.
- **Milestone detail** — roadmap 4.3 step 2 (`(app)/milestones/[id]/+page.svelte`),
  editable since 4.7 step 2 for edit roles (`can(role, 'edit')`); Read-only sees
  exactly the read-only page — no Edit button, no pickers, nothing editable in
  the DOM. The milestone is fetched in the browser (`GET /api/milestones/{id}`) behind a
  generation counter, with the task detail's cascade: `PageSkeleton`, a not-found
  `ErrorState` for both a 404 and a malformed id (the path decoder's 400 — no
  retry, a "← Milestones" action), and `ErrorState`-with-retry for network and
  server errors. Two columns at ≥900px (details a fixed 320px aside), DOM order
  stacked details-first below. The Details `<dl>` reports Status (`ui/StatusMark`;
  for manual milestones also `ui/HoldMark`, the 13% alert-amber row tint and the
  sentence "Set by hand. The computed status is <Label>."), Progress ("{done} of
  {total} tasks done - {percent}%" in `.fig` or "No tasks yet"), Target date,
  Owner and the created/updated stamps (`.fig`, `#lib/format.ts` `fmtStamp`);
  for edit roles the Owner row is an immediate-save `ui/Select` instead of
  text, and the Target date row becomes a date input in edit mode (see
  "Editing a milestone"). The Status row also carries the shared manual-status
  control in view mode (see "Setting a status by hand"), hidden while editing.
  The main column holds the description as plain text
  (`pre-wrap`, escaped) or "No description", then two panels that each fetch
  separately so a failed panel
  read never fails the page: `milestones/LinkedTasksPanel.svelte` over
  `GET /api/tasks?milestone_id={id}&limit=50` (title anchor to `/tasks/{id}`,
  neutral `#lib/task-status` label, due date, assignee, the neutral Blocked badge
  while blocked and not Done, "Show more" deduped by id) and
  `milestones/LinkedGoalsPanel.svelte` over `GET /api/milestones/{id}/goals?limit=50`
  (goal titles anchor to `/goals/{id}` since roadmap 4.4 step 2 delivered the
  goal pages; `ui/StatusMark` with `ui/HoldMark` and "computed <Label>" for
  manual goals; the owner). LinkedGoalsPanel also takes a `refreshNonce` prop compared
  against a plain seen value (the CommentPanel `discardNonce` pattern): a
  successful milestone save bumps it and the panel silently re-reads the goals
  rollup (rows stay on screen, no skeleton flash, stale responses dropped by
  the panel's own generation counter), while its reset effect still keys on
  the milestone id alone. On task detail in view mode the milestone row links
  here (see "Task detail").
- **Creating a milestone** — roadmap 4.7 step 1: a primary "Add milestone"
  button in the `/milestones` PageHeader actions and the same action on the
  unfiltered empty state, shown only to edit roles (`can(role, 'edit')`),
  opens `milestones/AddMilestonePanel.svelte` — the shared `ui/SidePanel`
  modelled on `board/AddTaskPanel` — with title (required, trimmed, client cap
  200 mirroring the shared task-form rule; the server checks non-blank only),
  description (`ui/Textarea`), an optional target date (hint "Leave blank if
  there's no deadline.") and an owner Select ("No owner" plus the active people
  from `GET /api/people`, fetched lazily with an in-panel loading/retry
  state). There is no status field: the server computes status (D19) and the
  create response is re-read after the recompute, so a past target date
  arrives Off Track. Submit runs client validation first (focus to the first
  invalid field; Enter in the title submits), then one `POST /api/milestones`
  (`owner_id` sent only when picked); failures land as ONE plain-language
  FormAlert with focus — the server's 400 wording verbatim, `user_not_found`
  → "That person no longer exists.", `user_deactivated` → "That person has
  been deactivated.", 429 in whole minutes, network and generic, through
  `#lib/milestone-form.ts` reusing the generic mapping in
  `#lib/task-form.ts` — while submitting the fields and Cancel are disabled
  and the panel refuses every close, and a dirty form vetoes closing through
  the shared ConfirmDialog (form resets on any close). On success the panel
  closes and the app `goto`s `/milestones/{new id}`.
- **Editing a milestone** — roadmap 4.7 step 2: a secondary "Edit" in the
  detail page's PageHeader actions (edit roles only) opens a form over the
  shared `Field`/`Input`/`Textarea` parts — title, description, target date —
  with Save and Cancel in an action row, reusing the create panel's validation
  and caps (`#lib/milestone-form.ts`). Save is a **direct `PUT
  /api/milestones/{id}` with no fresh GET beforehand**: unlike the task
  detail's full-replacement PUT (which carries fields the edit form doesn't
  show), `MilestoneRequest` carries exactly the three fields this form edits
  and the handler's `..existing` spread preserves only server-managed state
  (`status_override`, `owner_id`, `created_at`), so there is no stale client
  field for a fresh read to protect; blank description/date go out as `null`
  (omitted means cleared), the automatic status is never sent (D19) and the
  owner is never part of this PUT. Success replaces the milestone from the
  recomputed response — a target-date change can flip the StatusMark, the
  computed sentence, the percent and the page title — re-syncs the response's
  `owner` into the picker (the server-side spread carries a concurrent owner
  change through), announces "Saved." in the `aria-live` region and returns
  focus to the Edit button; failure is one FormAlert with focus through
  `milestoneSaveErrorMessage` (404 adds a "Back to milestones" link). While
  saving the fields, Cancel and the owner picker are disabled and
  `beforeNavigate` refuses in-app navigation; a dirty form vetoes Cancel and
  navigation through the shared ConfirmDialog ("Discard your changes?"),
  Discard continuing the vetoed destination. The Owner row in view mode is an
  immediate-save `ui/Select` for edit roles — "No owner" plus the lazily
  fetched `GET /api/people`, a deactivated current owner merged in as
  "<name> (deactivated)" and clearable — writing through `PUT`/`DELETE
  /api/milestones/{id}/owner`; success announces in the `aria-live` region,
  and a 404 `user_not_found` or 409 `user_deactivated` rolls the picker back
  exactly, refreshes the people list and shows one plain-language notice in
  the under-header `role="alert"` region (`milestoneOwnerErrorMessage`); a
  milestone-gone 404 falls through to the page's not-found state. One owner
  request in flight at a time. No status-override control lives in the edit form
  — it sits in the view-mode Status row (see "Setting a status by hand") and the
  page hides it while editing so a dirty form never races it. **Deleting**
  (roadmap 4.7 step 3) is a secondary "Delete
  milestone" button at the foot of the Details panel under a hairline divider
  (edit roles, view mode only — never adjacent to Edit/Save), opening the
  shared ConfirmDialog with the FK-verified consequences — `tasks.milestone_id`
  is SET NULL (tasks survive unlinked), goal links and progress history
  cascade, and the server recomputes the linked goals after the delete: the
  dialog says "<n> tasks will stay…", "unlinked from <g> goals" (goal count
  from a fresh `GET /api/milestones/{id}/goals?limit=1` on open; a failed read
  drops the number), "Its progress history is deleted too. This can't be
  undone." It refuses close while the DELETE is in flight, failures land in its
  error slot (`milestoneDeleteErrorMessage`); on 204 the app `goto`s
  `/milestones` with a one-shot flash Banner (`Deleted "<title>".`, handed over
  through goto's `state` option and dropped from `history.state` at mount so
  reloads stay quiet), and a 404 takes the same landing with "That milestone
  no longer exists."
- **Setting a status by hand** — roadmap 4.4 step 3: `ui/StatusOverrideControl.svelte`,
  one shared component in the Details **Status row** of both the goal detail and
  the milestone detail pages, shown only to edit roles (`can(role, 'edit')`) and
  sitting **beneath** each page's own status display — the StatusMark/HoldMark/row
  tint/"Set by hand…" sentence stay page-owned; the control only writes. Its
  resting state follows `status_source`: automatic → a secondary "Set status by
  hand"; manual → "Change status" (secondary) and "Return to computed" (ghost).
  Setting opens a Bits Dialog on the shared `dialogs.css` chrome (ConfirmDialog's
  body is one fixed `<p>` and cannot host a radio group) holding a Bits RadioGroup
  of the four `#lib/status` statuses each rendered with the shared `ui/StatusMark`,
  a "Computed right now: <Label>" reference line, the sentence "This stays until
  you return it to computed. The change is recorded in the progress history."
  (plus, for milestones, "Goals this milestone belongs to will count the status you
  set."), and primary "Set status" / secondary "Cancel". Nothing is preselected
  unless the status is already manual, when that override is; "Set status" is
  disabled until a pick, and while manual until the pick differs from the current
  override, but a pick equal to the current automatic status (while automatic) is
  allowed — it pins the status by hand. Returning is the shared ConfirmDialog
  naming the automatic status and how it is worked out ("…from its milestones" for
  a goal, "…task progress and the target date" for a milestone). Writes go through
  `apiRequest`: `PUT /api/{kind}s/{id}/status-override` with body exactly
  `{"status": "<snake_case>"}`, `DELETE` on the same path to return to computed;
  both answer 200 with the updated entity (the DELETE body is JSON, not the
  milestone-DELETE 204). On success the control hands the response to the page's
  `onchange` — a goal replaces the goal so its whole display follows; a milestone
  replaces the milestone, re-syncs the owner picker, and bumps LinkedGoalsPanel's
  existing `refreshNonce` so the linked goals' rolled-up statuses re-read silently
  (D19, no second refresh mechanism) — then it closes, announces politely, and
  returns focus to the control's primary button (closing before focusing, because
  Bits would otherwise restore focus to the just-swapped trigger and land on
  `<body>`). One request in flight across both dialogs; on the milestone page the
  control is hidden while the edit form is open (so a dirty form never races it)
  and mutually disables with the owner picker and the Edit save through a bindable
  `busy`. Failures run through `#lib/status-override.ts` (`statusOverrideErrorMessage`,
  reusing `milestone-form`'s 429-whole-minutes / network / generic wording plus its
  own 403 sentence, the server 400 verbatim), shown in a FormAlert inside the set
  dialog with focus moved to it or in ConfirmDialog's error slot, the dialog
  staying open with the selection intact; a 404 is not mapped — the control calls
  `onmissing` so the page falls through to its own not-found state. Every real
  set/clear lands as one `manual_change` progress snapshot (D21); the override is
  sticky until returned (D12).
- **Error pages** — both error boundaries render the shared
  `states/RouteError`, which reads `page.status` and `page.error` from
  `$app/state`: 403 as AccessDenied (the page's own message), 404 with a
  Back home link and no retry, 502 as "We couldn't reach the server", and
  anything else a generic message — the latter two with a retry. In the
  shell a retry `invalidateAll()`s; at the root it is a full reload,
  because the page never loaded. `(app)/+error.svelte` renders inside the
  shell and catches child-route and child-layout errors (the admin 403,
  the catchall 404). The root `+error.svelte` renders inside `BareLayout`:
  the `(app)` layout's own failure (API down → guard 502) falls through to
  the root boundary, which is also why the root frame must not depend on
  the user the failed load was supposed to fetch.

### Auth screens

Roadmap 6.4 adds the three signed-out screens. They live in the `(auth)`
group under the shell-less `BareLayout` and share `src/lib/styles/auth.css`
(a centred bare card, tokens only). None of them is a SvelteKit form
action: every auth request is a same-origin `fetch` from the browser to
`/api/auth/*` through `postJson` in `src/lib/api.ts`. That is deliberate —
the 2.8 rate limiter keys login and token-link routes on the **client IP**,
and a request relayed through the web container would pool every user
behind one shared address; it also means the web server never reads or
forwards the session `Set-Cookie` the API sets. `postJson` returns one
result type (`{ ok, status, code, message, retryAfter? }`), parsing the
`{"error":{"code","message"}}` envelope and `Retry-After`; a network
failure or a non-JSON body becomes `code: "network"` and it never throws.

- **Sign-in** — `(auth)/login/+page.server.ts` 303s a signed-in visitor to
  a validated `next` and otherwise reads `GET /api/auth/providers`, the
  validated `next` and the `error`/`notice` query values (notice accepts
  only `password_reset`). The email/password form renders **only** when a
  `credentials`-kind provider exists; each `redirect`-kind provider becomes
  one full-width "Sign in with …" button carrying `data-sveltekit-reload`
  (a `/api/*` URL is not a SvelteKit route) with the encoded `next` appended
  to its `login_url`; the "or" divider shows only when both kinds exist, and
  no providers at all renders a "Sign-in isn't set up yet" line. On
  submit the page runs cheap client checks (email present + `@`, password
  present), then POSTs `/api/auth/login`. Exactly one message is shown per
  failed attempt — 401 "That email and password don't match.", 429 a
  "Too many attempts. Please wait N minutes…" from `Retry-After`, network
  "We couldn't reach the server…", everything else generic — never which
  part of the server check failed; after a failure focus moves to the
  `FormAlert`.
- **Redirect safety** — `src/lib/safe-redirect.ts` `safeNext(raw, fallback)`
  is the one validator for any `next`/redirect value: a single leading `/`,
  never `//`, no backslash, no scheme, no control/whitespace character, at
  most 512 chars, and never one of the other auth screens — anything else
  returns the fallback. Both the `/login` load and the post-login `goto` go
  through it.
- **Accept-invite / reset-password** — `?token` pages. Their server loads
  set `Referrer-Policy: no-referrer` and `Cache-Control: no-store` so the
  one-time token never leaks into a referrer or is cached. On mount each
  POSTs `/api/auth/tokens/inspect` behind a pulsing skeleton (motion-aware);
  a missing, invalid, expired or wrong-purpose token renders "This link
  isn't valid any more" directly in the card (not a nested `StateCard`) with
  a "Go to sign in" ghost, while a network/429 failure gets a retryable
  state. A valid invite shows the role, the read-only email, a visually
  hidden `autocomplete="username"` anchor (so password managers fill the
  right field without a visible username box), an optional "Your name"
  (blank → the email's local part, matching the server's `Option<String>`
  display name), and New/Confirm password against the real 8-character
  minimum. Accepting returns 201 and signs the user in straight to `/`; a
  reset returns 204 and lands on `/login?notice=password_reset`, because the
  API revokes **every** session for that user (the previous one is dead).
- **Error wording** — `src/lib/auth-errors.ts` maps SSO failure codes to
  plain-language messages (the raw code is shown as small muted
  "Reference: …" text, never HTML) and shapes the generic post failure
  messages. There is no public signup screen (D1); "Forgot your password?"
  on `/login` is a plain-text pointer to an administrator, since
  self-service reset emails only arrive with 7.3 email delivery.
- **Form components** — `ui/Input.svelte`, `ui/PasswordInput.svelte`
  (Input plus a Bits UI Toggle show/hide with `aria-pressed` and a "Show
  password"/"Hide password" label), `ui/Field.svelte` (Bits UI Label +
  hint/error, wiring `aria-describedby`/`aria-invalid`), `ui/Select.svelte`
  (a Bits UI Select — one trigger button plus a portaled listbox for every
  picker in the app; the primitive owns open state, keyboard handling and
  ARIA, and the trigger keeps focus the whole time), `ui/Combobox.svelte`
  (a Bits UI Combobox — the server-driven searchable single-select: the page
  owns the options and the search via `onsearch`, the wrapper never filters;
  the primitive owns open state, keyboard handling and ARIA, and focus never
  leaves the input) and `ui/FormAlert.svelte`
  (`role="alert"`, `tabindex="-1"` so a failed submit can move focus
  there). Error copy carries the semantic error colour
  (`--minerva-error-text` — the Off Track hue, lifted toward paper in dark
  mode so small text clears 4.5:1); the alert icon plus the 3 px accent left
  border and the field's accent outline keep the signal from ever resting on
  colour alone. The same rule as the rest of the app (6.6): Bits UI
  is the headless layer for every interactive primitive, styled with CSS on
  the `--minerva-*` tokens; custom components remain only where no
  primitive exists.

Styling uses only the `--minerva-*` design tokens (6.2); the shell layout
tokens are the `--minerva-shell-*` set.

## Database migrations

Diesel migrations live in `server/migrations/` and are embedded in the
binary; the server applies any pending ones at startup (skip with
`server.run_migrations = false` in `minerva.toml`, or
`MINERVA_SERVER__RUN_MIGRATIONS=false`, e.g. when a dedicated migration job
owns the schema).
Concurrent startups are safe — application is serialized on a Postgres
advisory lock. Generate a new migration using the diesel CLI:

```sh
cd server
diesel migration generate add_first_table
```

## Sessions and authentication

Every sign-in method is an *auth provider* registered at startup in the
`AuthProviders` registry (`application/src/auth/provider.rs`). There are two
kinds:

- **Credential providers** verify credentials submitted to a login form.
  Today: `password` (Argon2id email/password).
- **Redirect providers** send the browser to an external identity provider
  and back through a callback route. Today: `oidc`, registered only when
  `oidc.issuer_url` is set — see `minerva.example.toml` for all the settings.

Any successful sign-in, from any provider, ends in the same cookie session
(`minerva_session`) issued by the `SessionService`; the server stores only
the SHA-256 hash of the token, never the raw value. Sessions sit behind the
`SessionRepository` port: Redis when a Redis URL is configured (`redis.url`,
via `REDIS_URL` or `minerva.toml`), Postgres otherwise.

The password provider **equalises login timing**: every attempt runs exactly
one Argon2id verification before any rejection is evaluated — against the
account's stored hash when one exists, otherwise against a process-wide dummy
hash that the adapter generates once with the same parameters as real hashes
(`PasswordHasher::verify_dummy`) — and only afterwards are the deactivated and
passwordless conditions checked. Unknown email, deactivated account,
passwordless account and wrong password therefore all cost one verification
and return the identical 401 body, so response time does not reveal which
accounts exist. This is a side-channel mitigation only: it throttles nothing
(login rate limiting is a separate 2.8 item) and covers the credential path —
the SSO redirect flow has no submitted secret to verify.

Sessions use **sliding expiry**: `SessionService::resolve` — which every
authenticated request runs through — slides a session's `expires_at` forward
by a full TTL (`DEFAULT_SESSION_TTL`, 30 days) whenever at least
`SESSION_TOUCH_INTERVAL` (5 minutes) has passed since the stored
`last_seen_at`. The stored timestamp is the only throttle state, so the rule
needs no in-memory bookkeeping and behaves identically across any number of
API nodes. The touch is conditional on the session still being live — a
revoked or expired one is a `NotFound`, never resurrected — and a failed
touch is logged at warn without failing the request: the session simply
keeps its current expiry. The `minerva_session` cookie carries a fixed, long
`Max-Age` (365 days) rather than the session's issue-time expiry: with
sliding expiry the server-side `expires_at` is the authority on validity,
and a cookie that outlives its session is harmless — the token simply stops
resolving.

Every Redis operation that writes more than one key issues its writes as a
single MULTI/EXEC pipeline: `create` writes the session hash, its id mapping
and the per-user index entry (with both TTLs) in one shot, and `delete`,
`delete_all_for_user` and the write phase of `touch_last_seen` do the same
for their removals and TTL refreshes — a crash mid-write cannot leave a
session without its id mapping or index entry. In Redis, expiry itself needs
no maintenance: the keys' native TTLs evict expired sessions, so
`purge_expired` there is a no-op.

The maintenance runner in `interface` (`src/maintenance.rs`) starts on every
node regardless of the session store (roadmap 3.13, step 5). It always
registers the two Postgres-only jobs: the status-recomputation sweep
(automatic statuses depend on today's date, so they go stale when a target
date passes even if nobody edits anything, and `recompute_all` refreshes every
milestone and goal) and the daily snapshot sweep (roadmap 3.14 — it ensures
every goal and milestone has one `daily` snapshot for the current UTC date;
see "Progress snapshots" below). When Postgres holds the sessions it also
registers the expired-session purge (with Redis, native TTLs evict them
instead), and when Postgres holds the rate-limit counters the counter purge
joins as well — so a node runs two jobs with Redis-backed stores and four
with Postgres-backed ones. Each job is a `MaintenanceJob` (name + advisory
lock key + async fn) with its own lock key, so the jobs tick independently. Each tick first takes a session-level Postgres advisory lock
with a try-lock — when another node holds it the tick skips silently, so
however many API nodes run, exactly one does each job's work per tick; the
first tick lands about 30 seconds after startup. While holding the lock it
runs the job and logs the processed count only when it is non-zero; a failing
tick warns and retries on the next hour. One `recompute_all` also runs at
startup (after migrations, before serving) so existing rows are backfilled
with fresh statuses; like the sweep it is best-effort — a failure warns but
does not stop startup.

The redirect flow (`interface/src/redirect.rs`) is generic over providers:

- `GET /api/auth/{provider}/login?next=` asks the provider for its
  authorization URL, stores the provider's pending state (plus the validated
  `next` destination) in an encrypted, HttpOnly state cookie scoped to that
  provider's path, and sends the browser off.
- `GET /api/auth/{provider}/callback` verifies the state cookie (signature,
  expiry, and that it was issued for *this* provider), hands every callback
  query parameter to the provider's `complete`, and on success issues the
  session cookie and redirects to `next`. Every failure redirects to the
  login page with a stable error code; the detail goes to the log only.

The OIDC protocol itself sits behind the `OidcProvider` port
(`OpenIdConnectProvider` implements it); `OidcAuthProvider` wraps that port
in the redirect-provider contract, including user lookup/linking decisions
and identity creation.

**Adding a provider:** implement `CredentialProvider` or
`RedirectProvider` in `application`, add an instance to the registry
construction in `interface/src/main.rs`. Nothing else changes — routing,
cookies, session issuance, and the `/api/auth/providers` listing all follow
from the registry.

**Rate limiting** (roadmap 2.8) caps the endpoints that accept secrets or
issue links, with fixed windows aligned to the epoch, so every node computes
the same boundaries from its own clock:

| Policy | Limit | Window | Bucket | Guards |
|---|---|---|---|---|
| `login_ip` | 30 | 15 min | client IP | `POST /api/auth/login` |
| `login_ip_email` | 10 | 15 min | client IP + normalised email | `POST /api/auth/login` |
| `token_link_ip` | 30 | 15 min | client IP | the three public token-link routes |
| `admin_issue_actor` | 60 | 1 hour | acting user's id | the invite and password-reset issue endpoints |

The handlers only build the subject string and call
`RateLimitService::hit`; a limited request answers 429 with the standard
error envelope plus a `Retry-After` header in whole seconds. The login checks
run before any credential work, so a limited attempt never reaches Argon2;
the admin checks run after the Admin extractor, so 401/403 still come first.
Every other route — including the SSO redirect flow — is unlimited.

Counters sit behind the `RateLimiter` port (`application::rate_limit`) with
the same storage selection as sessions: Redis when `redis.url` is configured
(a hit is one atomic INCR+EXPIRE pipeline; native TTLs evict expired
windows), Postgres otherwise (one row per key and window, incremented by a
single atomic upsert). The service hashes subjects with SHA-256 before they
reach the store — raw IPs and emails never touch it — and fails open: a
store error is logged at warn and the request allowed, because rate limiting
must never take login down. `rate_limit.client_ip_header` names the proxy
header carrying the real client address (the first comma-separated value
wins), falling back to the TCP peer address; with Postgres counters, the
hourly maintenance runner purges windows older than the longest policy
window.

What this does **not** cover: a distributed brute force against one account
from many IPs stays under every per-IP bucket (the per-pair bucket slows it,
but an attacker with enough IPs still gets 10 tries per 15 minutes per IP).
Account lockout after repeated failures is deliberately out of scope — the
per-IP caps plus Argon2's cost are the v1 answer.

### Invites and password reset

Both flows are one mechanism (roadmap 2.6): a single `account_tokens` table
holds either an invite (an email address plus the role the new account gets)
or a password reset (the user whose password changes). Only the SHA-256 hash
of the token is stored — the raw value appears once, in the link. Tokens are
single-use and expiring (7 days for invites, 24 hours for resets), and at most
one live token may exist per subject: partial unique indexes on `(email)` and
`(user_id)` make re-issuing replace the old token even under concurrent
issuers, and consumption is an atomic claim, so a link opened by two people at
once works for exactly one of them.

The rules live in `application::account_links::AccountLinkService`, not in
the handlers. The HTTP side is admin-only — `POST /api/invites`,
`GET /api/invites`, `POST /api/invites/{id}/revoke`,
`POST /api/invites/{id}/reissue`, `POST /api/users/{id}/password-reset` — plus
three public routes the link itself calls: `POST /api/auth/tokens/inspect`,
`POST /api/auth/accept-invite` and `POST /api/auth/reset-password`. Accepting
an invite creates the user with the invited role and signs them in; resetting
a password revokes all of the account's sessions. Links are built from
`server.web_base_url` (`/accept-invite?token=…`, `/reset-password?token=…`)
and are site-relative paths when that setting is unset.

Email delivery goes through the `AccountEmailSender` port; today its only
implementation is the no-op one, so a "send" fails gracefully and the link is
returned to the caller instead — the flow works fully without SMTP (D3), and
a real sender arrives with roadmap 7.3. Password reset is admin-initiated in
v1: an admin issues the link for a named user. The self-service "forgot
password" endpoint lands with 7.3, because it needs 2.8's rate limiting.

One edge case is handled deliberately: if an invited email signs in via SSO
before accepting, the account is created with the invite's role and the
pending invite is consumed, so the link then fails (the token is already used).
Expired or revoked invites are ignored, a pending invite never enables SSO
signup while `oidc.auto_create_users` is off, and linking to an existing user
never touches invites.

## Authorization

Authentication answers "who is this?"; authorization answers "may they do
this?". The policy lives in two layers:

- `domain::Role` (`admin`, `staff`, `read_only`) and `domain::Permission`
  (`ViewContent`, `EditContent`, `ManageUsers`), with an exhaustive,
  wildcard-free `Role::allows` matrix that lists every (role, permission)
  pair.
- `application::authz::authorize(user, permission)` — the single place a
  role decision is made. Future checks (ownership rules) land here, so no
  handler or extractor compares roles itself. Deactivated accounts are not
  a role question and are handled where the user row is resolved (below).

HTTP-level enforcement is three request extractors in
`interface/src/access.rs`, each wrapping the `AuthenticatedUser` session
extractor and asking `authz` for its permission:

| Extractor | Permission | Used by |
|---|---|---|
| `ViewAccess` | `ViewContent` | the GET goal/milestone/task routes, plus `GET /api/goals/{id}/milestones`, `GET /api/milestones/{id}/goals`, `GET /api/tasks/{id}/relations`, `GET /api/tasks/{id}/comments`, the three dashboard reads (`GET /api/dashboard/summary`, `/trends` and `/timeline`) and `GET /api/people` |
| `EditAccess` | `EditContent` | the POST/PUT/DELETE goal/milestone/task routes, plus `PUT`/`DELETE /api/goals/{id}/status-override` and the milestone equivalent, plus `PUT`/`DELETE /api/goals/{goal_id}/milestones/{milestone_id}`, plus `POST /api/tasks/{id}/relations` and `DELETE /api/tasks/{id}/relations/{relation_id}`, plus `PATCH /api/tasks/{id}/status`, plus `PUT`/`DELETE /api/tasks/{id}/assignee`, `PUT`/`DELETE /api/goals/{id}/owner` and `PUT`/`DELETE /api/milestones/{id}/owner`, plus the task-comment writes (`POST /api/tasks/{id}/comments`, `PUT`/`DELETE /api/tasks/{id}/comments/{comment_id}`) |
| `AdminAccess` | `ManageUsers` | the `/api/users` routes, the invite and password-reset routes (`/api/invites`, `/api/users/{id}/password-reset`) and the temporary `/debug/*` routes (until their roadmap items replace them) |

A missing or invalid session is a 401; a valid session whose role lacks the
permission is a 403 with the standard error envelope (`forbidden`). Handlers
declare their required level in their signature — no inline role checks.
`GET /api/auth/me` requires only a session (any role); login, logout,
providers, the redirect flow, the invite/reset token routes
(`/api/auth/tokens/inspect`, `/api/auth/accept-invite`,
`/api/auth/reset-password`), `/health` and the API docs stay public. The public list is an explicit allowlist in
`interface/src/access_tests.rs`: adding a route without an extractor or an
allowlist entry fails the tests.

Roles are stored on `users.role`; a change takes effect on the next request,
because every authenticated request re-resolves the user row.

### User administration

The admin-only Users API (`/api/users`, roadmap 2.4) lists users and changes
a user's role or active state. The rules live in
`application::user_admin::UserAdminService`, not in the handlers:

- An administrator cannot change their own role or deactivate themselves.
- The last **active** administrator can never be demoted or deactivated, so
  there is always someone who can manage users again. A deactivated
  administrator does not count as active.

The last-admin rule must hold under concurrent requests, so the write goes
through `UserRepository::apply_access_change`: a single Postgres transaction
guarded by a transaction-level advisory lock that re-checks the active-admin
count after acquiring it. Concurrent changes serialize on the lock instead of
interleaving between the count and the write.

Deactivation sets `users.deactivated_at`, revokes all of the user's sessions
(`SessionService::revoke_all_for_user`), and refuses new sign-ins — password
login fails as invalid credentials and OIDC completion rejects the account.
The per-request re-resolution above is the backstop: an already-issued session
stops working on its next request even if it races the revocation.

The very first admin comes from the first-admin bootstrap (roadmap 2.5): at
startup, only while the users table is empty, `application::bootstrap`
creates the configured admin — a password account, with the password
supplied via environment variable or `*_file`, never in a committed config.
The check-and-insert runs as one Postgres transaction under an advisory lock
(`UserRepository::create_if_no_users`), so racing starts cannot both create
an admin; once any user exists the bootstrap never runs again and can never
reset a password or modify an existing account. All other accounts are
created by SSO (while `oidc.auto_create_users` is set) and, later, by
invites (roadmap 2.6); afterwards, admins manage roles and active state
through this API.

### SSO group mapping

While at least one group-to-role rule exists, the role of every user signing
in via SSO is recomputed from the IdP's groups claim (roadmap 2.7, D15);
while none exists, roles and flags are never touched. The rules live in
`sso_group_role_rules` — one per group name, admin-managed through the
admin-only `/api/sso/group-rules` API — and the mapping itself is pure domain
logic: `domain::resolve_role` matches exact, case-sensitive trimmed group
names, keeps the **least permissive** of several matched roles, and falls
back to Read-only (`SSO_FALLBACK_ROLE`) when nothing matches — including a
missing or malformed groups claim.

The application service is `application::sso_roles::SsoRoleService`, called
by the OIDC provider after the user is resolved or created and after the
deactivated-account rejection:

- A new SSO account is created with the computed role and
  `role_managed_by_sso = true`; a pending invite for its email is still
  consumed, but its role is ignored while rules exist (honoured when they do
  not).
- An existing user's role moves to the computed one at every login — the IdP
  is the source of truth. Linking an existing account to an SSO identity
  follows the same rule.
- The first-admin bootstrap account is exempt via `sso_role_exempt` and is
  never recomputed.
- As a backstop for everyone, recomputation never demotes the last active
  administrator: the change is skipped (role and flag both untouched) and a
  warning names the account's email and the computed role.

The write goes through `UserRepository::apply_access_change` with
`AccessChange::RoleManagedBySso`, so the role and the flag change in the same
advisory-locked transaction as every other access change, under the same
last-admin guard. Roles are re-resolved per request (above), so a changed
role takes effect on the user's next request without any session revocation.

While any rule exists, a role SSO recomputed (`role_managed_by_sso = true`)
is locked against hand edits: `UserAdminService::change_role` answers 409
(`role_managed_by_sso`) and every user response reports the flag's effective
value (the flag AND any rule exists). Deleting the last rule frees such roles
for hand edits again; the stored flag then simply stops being enforced.

### Status computation

Goals and milestones each carry an **automatic status** that is *computed*
from their data (roadmap 3.13, D19) rather than entered by a client. The
computed value is **persisted** in the `status` column, not derived on read:
the list filters of roadmap 3.16 match `status` against the stored effective
status in one SQL query, and deriving date-dependent rules per row on every
read would move that arithmetic into the read path for no benefit.

**Milestone rule** (`domain::progress::compute_milestone_status`, applied in
order with the milestone's task counts, its target date and today):

1. `Complete` when it has at least one task and every task is Done.
2. `OnTrack` when it has no target date.
3. `OffTrack` when the target date is in the past (`target_date < today`).
4. Otherwise a schedule gap: `expected − percent_complete`, where
   `percent_complete` is done/total and `expected` is the fraction of the
   window from the milestone's creation date to its target date that has
   elapsed (clamped to 0..=1; a target on or before the start date counts as
   fully elapsed). A gap below `SCHEDULE_GAP_AT_RISK` (0.20) is `OnTrack`,
   below `SCHEDULE_GAP_OFF_TRACK` (0.40) is `AtRisk`, and at or beyond it is
   `OffTrack`.

**Goal rollup** (`Goal::compute_status_from_milestones`) reads the *effective*
statuses of its linked milestones: no milestones is `OnTrack`; all Complete is
`Complete`; OffTrack when the off-track milestones are half of the incomplete
ones or more; AtRisk when any milestone is OffTrack or AtRisk; otherwise
OnTrack.

The computation itself lives in
`application::status_computation::StatusComputationService`: it reads the
named milestones, fetches their task counts with one grouped lookup
(`TaskRepository::task_counts_for_milestones`), applies the rules with "today"
from the `Clock` port (`SystemClock`, UTC calendar date — D19), and writes each
changed value through `set_automatic_status` (a single-column write that is a
no-op when unchanged). `recompute_all` walks every milestone and then every
goal in batches of 200.

**Triggers.** The automatic status is refreshed best-effort after every
mutation that can change it, inside the mutation service — the write has
already committed, so a recompute failure only warns (the sweep below heals
any miss) and never fails the request: milestone create/update/delete
(`MilestoneService`), task create/update/delete (`TaskService`) and board
transitions (`TaskStatusService`), goal↔milestone link/unlink
(`GoalMilestoneLinkService`), a milestone status-override set/clear
(`StatusOverrideService` — the override changes the effective status that
feeds linked goals' rollups; a goal's own override feeds nothing, so it
recomputes nothing), and goal create (`GoalService`; a goal's automatic status
depends solely on its linked milestones, so its update/delete recompute
nothing). Milestones are always recomputed before the goals that read them.

**Scheduled refresh.** A target date passes even when nobody edits anything,
so two scheduled runs backstop the per-mutation triggers: one full
`recompute_all` at server startup (best-effort; no advisory lock — unchanged
rows write nothing, so concurrent multi-node backfills are harmless), and an
hourly maintenance job (`interface::maintenance::recompute_statuses`,
advisory lock key `MNVRRCMP`) that every node ticks but exactly one performs.
Staleness is therefore self-healing: any missed or failed recompute is
corrected by the next tick.

**Wire format.** Every goal and milestone response reports the effective
`status`, its `status_source` (`"automatic"` or `"manual"`), and
`automatic_status`, the stored computed value even while an override is
active. Milestone responses additionally carry `task_counts: {total, done}`
and `percent_complete` (0–100), resolved with one batched counts lookup per
response or page, like person summaries. Goal responses (roadmap 3.17, D23)
additionally carry `milestone_count` (u32), `task_counts: {total, done}` and
`percent_complete` (0–100) as READ-TIME rollups over the goal's linked
milestones — a goal's progress is the sum of its milestones' task counts, a
milestone shared across goals counting in full under each — resolved with
exactly two lookups per response or page (`milestone_ids_for_goals`, then one
`task_counts_for_milestones` over the deduplicated union), never stored or
snapshotted. The automatic status is no longer
client-writable: the create and update request bodies have no `status` field,
and because those DTOs derive `Deserialize` without `deny_unknown_fields`, a
`status` sent by a client is silently ignored rather than rejected. New goals
and milestones start from their computed value.

### Status overrides

Goals and milestones each carry a **manual status override** on top of their
automatic status (roadmap 3.2). Storage is a nullable `status_override` column
on both tables (migration 20261006000002, same four-value CHECK as the
`status` columns); the domain types expose it through `effective_status()` —
the override when set, otherwise the automatic status — and
`status_source()`, which is `ManualOverride` only while an override is active.

Overrides are **sticky**: a normal update never writes the column (the
repository's `update` omits it), and 3.13's recomputation writes only through
`set_automatic_status`, so a recomputation can neither change nor clear an
override. The only write path for the override itself is
`set_status_override(id, Option<Status>)`, where `None` clears it — and since
the automatic status is kept fresh by the recomputation (above), clearing an
override returns the effective status to a current computed value, never a
stale one.

The endpoints are `PUT`/`DELETE /api/goals/{id}/status-override` and the
milestone equivalent — Staff or Admin (`EditAccess`); both verbs answer 200
with the updated entity, whose response reports the effective `status` plus a
`status_source` of `"automatic"` or `"manual"`. The rules (an unknown id is a
404; setting the value already set, or clearing when none is set, is an
idempotent no-op) live in
`application::status_override::StatusOverrideService`, not in the handlers.

After every successful set or clear the service calls the
`StatusSnapshotTrigger` port with a `StatusChangeTarget::{Goal, Milestone}`;
the real implementation (roadmap 3.14) records a `manual_change` progress
snapshot of the changed entity — see "Progress snapshots" below. The hook is
best-effort like email delivery: a failure logs a warning and the override
still succeeds. `NoopStatusSnapshotTrigger` remains as a test double for the
handler suites that do not exercise snapshots.

### Progress snapshots

A progress snapshot records ONE goal's or milestone's effective status at a
moment (roadmap 3.14, D21). The `progress_snapshots` table — reshaped by
migration 20261119000001 — stores the entity reference (the M1 foreign keys,
still `ON DELETE CASCADE`), the effective `status` plus its `status_source`
(`computed` or `manual_override`), the `taken_at` instant, the UTC
`snapshot_date`, a `reason` of `daily` or `manual_change`, and — for
milestones only — the percent complete. There are no per-task-edit snapshots
and no goal percentage (D21).

Two things write rows. **Manual changes:** after each successful override
set/clear, the trigger implementation calls
`ProgressSnapshotService::record_manual_change`, which records one snapshot of
the changed entity only — idempotent no-ops write nothing, and a milestone
override does not snapshot its linked goals: their rollup change is derived,
and the daily sweep records it. **The daily sweep:** an hourly maintenance
job (`interface::maintenance::record_daily_snapshots`, advisory lock key
`MNVRSNAP`) calls `ProgressSnapshotService::ensure_daily_snapshots()`, which
asks the repository for every goal and milestone missing a `daily` row for
today's UTC date, returns immediately when none are missing, otherwise runs
`recompute_all` first so a stale automatic status is refreshed before it is
recorded, loads the missing entities fresh in batches of 200 (one grouped
task-count lookup per milestone batch) and inserts one `daily` snapshot per
entity. The sweep is idempotent by construction: partial unique indexes on
(goal_id, snapshot_date) and (milestone_id, snapshot_date) restricted to
`reason = 'daily'`, plus `ON CONFLICT DO NOTHING` on the batch insert, make a
second insert — from the same node or another — a no-op, so catch-up after
downtime or a mid-day creation needs no separate scheduler; days are UTC like
D19.

History rows cascade-delete with their entity; there is no retention policy in
v1 (about one row per entity per day). Reading the history back belongs to
3.15 (the dashboard API), which takes the latest snapshot per entity per day.

### Dashboard API

The dashboard (roadmap 3.15, D22) is three read-only endpoints under
`/api/dashboard`, open to every signed-in role (`ViewAccess`), answering plain
JSON documents: not paginated (small and bounded, like users and people), no
caching (D11), no export (D10). They are served through a dedicated
**read-model port** — `application::ports::DashboardRepository`, with the
Postgres implementation in `infrastructure` — rather than the entity
repositories: the dashboard's questions (counts by effective status, a per-day
snapshot series, one ordered view of both entities plus their links) do not
map onto any single entity repository's methods, and a read-model port keeps
those shapes from leaking into the write-side ports.
`DashboardService` (`application::dashboard`) assembles the responses: for
the timeline it resolves owners with exactly one deduplicated
`summaries_by_ids` call for both lists together and percent complete with one
grouped `task_counts_for_milestones` lookup, like the other person-summary and
task-count reads.

- **`GET /api/dashboard/summary`** — live counts of goals and milestones by
  **effective** status (D12: the override when set, else the stored value),
  all four statuses always present with zeros filled in, each status carrying
  how many of its items are manually set, plus the list of manually set items
  with their automatic status alongside and an `as_of` timestamp. The counts
  come from the stored statuses — the same values 3.13 persists — not
  recomputed on read.
- **`GET /api/dashboard/trends?from=&to=`** — the progress series, from the
  snapshot history (D21) only, never live data: for each UTC day, each
  entity's latest snapshot of that day regardless of reason, with no
  carry-forward — a day without snapshots is omitted, not invented. Goals and
  milestones are separate series; each day reports counts per status, a total
  and a manual count, and milestone days additionally the average percent
  complete (one decimal, null when none was recorded). The window is inclusive
  UTC dates, defaulting to the last 90 days ending today, at most 366 days;
  anything invalid is a 400 `invalid_query` naming the parameter.
- **`GET /api/dashboard/timeline?target_after=&target_before=`** — every goal
  and milestone in the shared default order (3.16), each with its start date
  (the UTC calendar date of creation, D19), nullable target date, effective
  status plus `status_source` and automatic status, owner as a person summary
  or null (never the email), and — for milestones — percent complete; goals
  additionally carry the ids of their linked milestones. The optional inclusive
  `target_after`/`target_before` bounds follow the list-endpoint semantics:
  with either bound present, undated rows never match; with neither, undated
  rows are included last; an inverted range matches nothing rather than
  erroring. A goal inside a window keeps the id of a linked milestone outside
  it — the links are listed regardless of the bounds, so the UI can render the
  link without a second request.

All three are read-only: they write nothing, fire no snapshot trigger (D5) and
run no status recomputation (3.13).

### Measured goals

A goal's progress is a value staff measure outside the app and enter as dated
check-ins (roadmap 3.18, decision D24) — a measure on the goal (numeric — unit
label, start value, absolute target value, direction derived, never stored — or
yes/no) plus an explicit start date (default: the creation date) and an
optional cadence, rather than a rollup of milestone completion. Built and
served: `POST /api/goals` requires the `measure` and takes the optional
`start_date` (today UTC) and `checkin_cadence` (`none`);
`PUT /api/goals/{id}/measure` (Staff/Admin) rewrites the three settings — a
numeric measure with check-ins can never be switched to yes/no (409) — while
the ordinary update never touches them; a target before the start is refused
with one plain-language message on every write path. Dated check-ins live in
`goal_checkins` and read and write through `/api/goals/{id}/checkins` — the
list for any signed-in role (D16 envelope, newest first), create/edit/delete
for Staff or Admin with the acting user recorded as `entered_by` (a person
summary, SET NULL on deletion like D17); a future measured-on date, a note
over 1000 characters and any value on a yes/no goal are refused, and a
check-in reached through the wrong goal is indistinguishable from a missing
one. Every goal response carries `measure`, `start_date`, `checkin_cadence`,
`latest_checkin` and the clamped `measured_percent`, resolved with exactly one
`latest_for_goals` lookup per response or page. The optional milestone
check-in reminder (3.18 step 4) lives on the goal↔milestone link row as
`prompts_checkin` — set through `PUT /api/goals/{goal_id}/milestones/{milestone_id}/checkin-prompt`
(Staff/Admin, idempotent, writes nothing on a repeat) and reported on both
link lists; it never blocks or requires anything. `milestones.completed_at`
records the last instant the *computed* status moved into Complete — stamped
and cleared only by the automatic-status writer, untouched by a manual pin,
an ordinary update or creation — and rides on every milestone response as the
hook 4.8's "Record a check-in?" prompt will read. Still planned (3.20,
4.8): open goals will report a health status (On Track / At Risk / Off Track)
from the latest value against the straight line from start to target, falling
back to the milestone rollup until a measurement beyond the baseline exists;
`status_basis` (`measured` or `delivery`) tells the two apart, and overrides
(D12) still win. The task-summed aggregates on goal responses (3.17, D23) are
delivery progress, shown beside — not instead of — measured progress; the
close-out below is where the two get frozen together.

Close-out storage (3.19 step 1, D24) keeps a closing as its own row in
`goal_closures` — never as fields on the goal — freezing the outcome
(achieved / not_achieved), the optional note, the closer and closing instant,
the final measured value, the measure and dates as they stood at closing, and
a delivery snapshot (the milestone and task counts of that moment), so later
reporting can compare delivery with outcome. At most one closure per goal is
*current* (never reopened); the partial unique index
`(goal_id) WHERE reopened_at IS NULL` is the single arbiter, and a second
current closure is the repository's typed `AlreadyClosed`. Reopening stamps
who, when and why onto the current closure with one conditional
`UPDATE ... WHERE reopened_at IS NULL RETURNING` and frees the slot; a goal
without a current closure is the typed `NotClosed`. Accepted race window: a
close is a check ("is the goal open?") followed by an insert, and two
concurrent closes can pass the check together — the unique index turns the
loser into `AlreadyClosed`, so the one-current-closure rule never depends on
the check. Reopening has no such window: the conditional write is the whole
reopen, so the racing second reopen loses the `WHERE` and is refused rather
than re-stamping the record.

The close/reopen service and the write lock (3.19 step 2) keep the rules
outside the handlers. `GoalClosureService::close` reads live data at the
moment of closing: the frozen final value is the latest check-in's and only
for a numeric measure (a yes/no or unmeasured goal issues no check-in query
at all), and the delivery snapshot costs exactly two lookups — the goal's
linked milestone ids, then one task-count query over them. The service
deliberately holds no milestone repository: `milestones_total` is the
*linked* count, the same number the 3.17 rollups read, and the one deviation
from a literal "count of milestones" reading. `reopen` stamps through the
conditional writer and then recomputes the goal best-effort — a failed
recompute only warns, the reopen stands and the sweeps heal. `GoalLock` sits
in front of every goal write surface — goal update and delete, owner
set/clear, goal status override, measure settings, check-in create/update/
delete, milestone link/unlink and the check-in prompt — answering its typed
`GoalClosed` (409 `goal_closed` over HTTP) before any store call, validation
or idempotent path. Reads are never locked, goal create is never locked, and
milestones are never locked: closing a goal freezes the goal row, its
check-ins and its links, not the milestones' own lives. Closed goals also
drop out of the automatic refresh — `recompute_goals` (the single funnel for
every post-write recompute, the goal rollup for milestones and the hourly
sweep alike) and the daily snapshot sweep each ask `closed_goal_ids` once per
batch and skip the closed ones, so a closed goal's stored status and snapshot
history stay frozen while its linked milestones keep computing. Related
root-cause fix: a recompute write that loses its row to a concurrent delete
mid-sweep is now a per-row skip, not a sweep-aborting error — the recompute
error contract always promised unknown ids are skipped, and the write path
now holds that line too.

The close-out HTTP surface (3.19 step 3) is three endpoints over those
services. `POST /api/goals/{id}/close` (Staff/Admin) answers 200 with the
goal response carrying the new `closure` object; a note over 2000 characters
is a plain 400 and a second close the 409 `goal_already_closed`.
`POST /api/goals/{id}/reopen` guards with its own `ReopenAccess` extractor
over the Admin-only `Permission::ReopenGoal`, validates the required reason
before the closed check (so an open goal answers 409 `goal_not_closed`, and a
blank or over-long reason 400), and the locked goal becomes writable again
behind it. `GET /api/goals/{id}/closures` is the plain newest-first history
for any signed-in role. Every goal response surface carries `closure` —
including `closed_by`/`reopened_by` as person summaries — resolved with
exactly ONE `current_for_goals` call per response or page and none for an
empty page, the closers folded into the shared `summaries_by_ids` batch.
`GET /api/goals?outcome=` filters on the current closure — `open` /
`achieved` / `not_achieved`, comma-separated or repeated, selections OR
together — as one EXISTS (or NOT EXISTS for `open`) over the partial-unique
current-closure index. The step-2 write lock reads over HTTP as 409
`goal_closed` with the message "This goal is closed. An administrator can
reopen it." on every locked route.

### Goal↔milestone links

Goals and milestones are related through the `goal_milestones` table (roadmap
3.4) — a plain many-to-many: a goal may link to many milestones and a
milestone to many goals, and deleting either end removes its links (the
foreign keys cascade). The endpoints needed no new migration; the table has
existed since M1 with its pair primary key. The check-in reminder flag
(roadmap 3.18, D24) lives here too — `prompts_checkin` on the link row, never
on the milestone itself: a fresh link starts false, relinking keeps the
stored value and unlinking drops it with the row.

The rules live in `application::goal_milestone_links::GoalMilestoneLinkService`,
not in the handlers:

- Linking and unlinking are **idempotent** — linking an already-linked pair or
  unlinking an unlinked one is a no-op (the insert is `ON CONFLICT DO NOTHING`,
  so racing duplicates cannot error) — and both still answer 204.
- Both ids must exist before either verb acts: the goal is checked first, then
  the milestone; an unknown id is a typed `GoalNotFound`/`MilestoneNotFound`.
- The listings are paginated (D16) and return full goals/milestones in the
  shared default order: target date (nulls last), then creation time, then id.

The routes are `PUT`/`DELETE /api/goals/{goal_id}/milestones/{milestone_id}` —
Staff or Admin (`EditAccess`), both answering 204 with no body — and
`GET /api/goals/{id}/milestones` plus `GET /api/milestones/{id}/goals`, open to
any signed-in role (`ViewAccess`), taking only `limit` and `offset` and
answering 200 with the D16 envelope whose items are the standard goal/milestone
responses (effective `status` plus `status_source` included) — see "List
pagination, filtering and ordering". Unknown ids are 404s with distinct `goal_not_found`/
`milestone_not_found` codes, so a client can tell which of the two ids it sent
was missing. Linking does not fire the snapshot hook: status computation is
3.13's and snapshots 3.14's (D5).

### Task relations

Tasks are related through the `task_relations` table (roadmap 3.6, D4) with
**one canonical row per relationship**. The API accepts three relation types
from the path task's perspective — `blocks`, `blocked_by` and `relates_to` —
but storage keeps a single form: a submitted `blocked_by` is normalised on
write to a `blocks` row with the endpoints swapped, and a `relates_to` stores
the lower task id as the source. Both views are then derived per task when
reading (`TaskRelation::as_seen_by`), so there is exactly one row no matter
which side created the relation or which type it used.

The guarantees live in the database, not in application checks that could
race: migration 20261007000001 adds a `CHECK (source_task_id <>
target_task_id)` self-relation constraint and unique indexes on the unordered
pair — `(LEAST(source, target), GREATEST(source, target))` — for `blocks` and
for `relates_to`, so duplicate pairs and direct reverse loops (two tasks
blocking each other) are impossible at the database level with no race
window. The same migration first deletes offending rows on existing
databases: self-relations are removed, and duplicate or reversed pairs keep
only the oldest row (earliest `created_at`, then lowest id). Pre-existing
`blocked_by` rows are left as-is — they violate none of the new constraints,
and application writes no longer produce them.

The rules live in `application::task_relations::TaskRelationService`, not in
the handlers:

- Creating a relation checks that both tasks exist (a missing path task and a
  missing related task are distinct 404s), rejects a task relating to itself,
  and lets the unique indexes reject duplicates and reverse loops — surfaced
  as typed `RelationExists`/`ReverseRelationExists` errors.
- Deleting requires the relation to involve the task named in the path; a
  relation that belongs to other tasks answers the same 404, so its
  existence is not leaked.
- Listing returns every relation the task participates in, from its
  perspective, each with a summary of the other task (id, title, current
  status), ordered by creation time then id.

The routes are `POST /api/tasks/{id}/relations` and
`DELETE /api/tasks/{id}/relations/{relation_id}` — Staff or Admin
(`EditAccess`), answering 201 with the new relation and 204 — plus
`GET /api/tasks/{id}/relations`, open to any signed-in role (`ViewAccess`),
answering 200 with an array of `{id, relation_type, related_task: {id, title,
status}, created_at}`. A self-relation is a 400 (`self_relation`); a
duplicate or the opposite blocking relationship is a 409
(`relation_exists`/`reverse_relation_exists`); unknown tasks are 404s with
the generic `not_found` code, the message naming which of the two ids was
missing; a missing or unrelated relation on delete is a 404
`relation_not_found`. Longer cycle detection (A blocks B, B blocks C, C
blocks A) is deliberately out of v1.

Every task response also reports whether the task is currently blocked
(roadmap 4.1): `is_blocked` is true while at least one task that blocks it —
through a canonical `blocks` row or a pre-existing legacy `blocked_by` row —
is not in the Done column; `relates_to` never blocks (the same rule as
`Task::is_blocked`). It is derived, not stored, and resolved in batch:
`TaskRepository::blocked_task_ids(&[TaskId]) -> HashSet<TaskId>` answers one
grouped read for a whole response or page — one query per stored form, each
filtering on its indexed endpoint (`target_task_id` for canonical rows,
`source_task_id` for legacy ones) and excluding Done blockers — so a page of
fifty cards costs one lookup instead of one per card, and an empty page issues
none. The handlers call it once through the shared `resolve_blocked_ids`
helper in `interface::tasks`, beside `resolve_summaries`.

### Task board transitions

The drag-and-drop task board moves cards between columns through
`PATCH /api/tasks/{id}/status` (roadmap 3.7, D6). The move is a single-column
write: `TaskRepository::set_status` issues one `UPDATE … RETURNING` that sets
only the status column and `updated_at`, so a concurrent edit of any other
field through `PUT /api/tasks/{id}` cannot be clobbered — there is no
load-modify-save round trip. An unknown id matches no row and surfaces as the
typed not-found error.

The rules live in `application::task_status::TaskStatusService`:

- Any column may move to any other, including Done back to Backlog — v1 has
  no workflow restrictions (D6).
- A blocked task is never refused; flagging a move past unfinished blockers
  is the UI's call (D6), not the API's.
- Setting the column a task already has is an idempotent no-op: the service
  answers with the stored task without writing, so `updated_at` is untouched.

A board move does not fire the snapshot trigger and does not touch goal or
milestone status computation (D5): snapshots are 3.14's and computed status
3.13's. The route is Staff or Admin (`EditAccess`) and answers 200 with the
updated task in the standard task response shape; an unknown task is a 404,
and an unknown status string a 400 from JSON parsing before the handler runs.

### List pagination, filtering and ordering

The six list endpoints — `GET /api/tasks`, `GET /api/goals`,
`GET /api/milestones`, the two goal↔milestone link lists and a task's comments
(roadmap 3.10/3.12, D16) — answer a shared envelope instead of a bare array:

```json
{ "items": [ … ], "total": 42, "limit": 50, "offset": 0 }
```

`total` counts every row matching the filters, ignoring paging. Paging is
limit/offset: `limit` accepts 1–200 and defaults to 50, `offset` must be ≥ 0
and defaults to 0. A malformed or out-of-range value is a 400 `invalid_query`
naming the parameter — values are never clamped — and an offset past the end
of the result is simply an empty page with the correct total. Every list goes
through a small application service (`application::task_list`, `goal_list`,
`milestone_list`, `task_comments`, or the goal–milestone link service) so the
handlers never touch a repository.

Each endpoint's filters:

- Tasks: `status` (comma-separated and/or repeated), `milestone_id`,
  `assignee_id` (a UUID, roadmap 3.11), `q` (case-insensitive literal
  substring on the title, trimmed, at most 100 characters; `%`, `_` and `\`
  match literally) and inclusive `target_after`/`target_before`
  (`YYYY-MM-DD`) that never match undated tasks.
- Goals and milestones: the same minus `milestone_id`, with one difference —
  `status` matches the **effective** status (the manual override when set, else
  the automatic value; roadmap 3.2), which in Postgres is
  `COALESCE(status_override, status)`.
- The link lists take only `limit` and `offset`: the path id is the filter.
- A task's comments take only `limit` and `offset` too: the path task is the
  filter, and the order is oldest first — `created_at`, then id — the shared
  default without its target-date term, which a comment does not have.

No filter can 404: an unmatched filter — including an unknown `milestone_id`
or `assignee_id` — is a 200 empty page. (An unknown *path* id on the link
lists still 404s.)

Ordering is one shared default for every list, not client-selectable (roadmap
3.16): target date ascending with undated rows last, then `created_at`, then
id. With a total count and a stable order, pages are deterministic — walking
the pages reassembles the full result exactly once. There is no `sort`
parameter in v1; manual card ordering would be the reason to add one.

Migration 20261008000001 adds `idx_tasks_status` and
`idx_tasks_list_order (target_date NULLS LAST, created_at, id)` for the task
list; migration 20261013000001 adds `idx_tasks_assignee_id` for the assignee
filter (roadmap 3.11); goals and milestones have no indexes yet — school-scale
row counts do not justify one, and the effective-status filter is an expression
over two columns that a plain b-tree cannot serve.

Deliberately **not** paginated: `GET /api/users`, `GET /api/invites`,
`GET /api/sso/group-rules`, `GET /api/people`, `GET /api/tasks/{id}/relations`
and the three dashboard reads (`GET /api/dashboard/summary`, `/trends` and
`/timeline`) — each is small and bounded, so a bare array or a single document
stays the simpler contract.

### Assignees and owners

Tasks have one optional **assignee**; goals and milestones each have one
optional **owner** (roadmap 3.11, D17). Storage is a nullable user reference
on each table (`tasks.assignee_id`, `goals.owner_id`, `milestones.owner_id`,
migration 20261013000001) with `ON DELETE SET NULL`: deleting a user leaves
their assignments in place as unassigned rather than failing or cascading.

A person is rendered everywhere as a **person summary** — `{id, display_name,
active}`, never the email (D17). Task responses embed it under `assignee`,
goal and milestone responses under `owner` (`null` while unset); a deactivated
person still renders, flagged by `active: false`. Summaries are filled in
batch: one `UserRepository::summaries_by_ids` call per response or page
(`resolve_summaries` in `interface/src/people.rs`), not one query per row.

The dedicated endpoints are Staff or Admin (`EditAccess`) and answer 200 with
the updated entity in its standard shape:

- `PUT /api/tasks/{id}/assignee` (body `{assignee_id}`) and
  `DELETE /api/tasks/{id}/assignee`,
- `PUT /api/goals/{id}/owner` and `PUT /api/milestones/{id}/owner` (body
  `{owner_id}`), each with a `DELETE` equivalent.

Creating a task, goal or milestone accepts the same optional id and validates
it with the same check. The rules live in
`application::assignment::AssignmentService`, not in the handlers:

- The target entity is checked before the user: an unknown task, goal or
  milestone is a 404 even when the user id is also unknown; an unknown user is
  a 404 `user_not_found`, a deactivated one a 409 `user_deactivated`.
- Setting the value already set, or clearing one that is not set, is an
  idempotent no-op that returns the entity without writing, so `updated_at` is
  untouched.
- Clearing never looks the user up: it works even when the current assignee
  or owner has since been deactivated.

The writes are single-column — `TaskRepository::set_assignee` and the
goal/milestone `set_owner` ports issue one `UPDATE … RETURNING` of only the
reference and `updated_at`, so a concurrent edit of any other field cannot be
clobbered; an ordinary update never changes or clears the reference (the
repository's `update` omits the column). Like board moves, no snapshot trigger
fires and nothing is audited (D5, D9).

`GET /api/people` (any signed-in role, `ViewAccess`) lists every **active**
user as a person summary, ordered by display name then id — the data for the
UI's pickers. Deactivated accounts are excluded there but still render on the
entities they were assigned to. It sits beside the admin-only
`GET /api/users` deliberately: the picker needs names for every signed-in
role, while `/api/users` is the management surface (full user rows, role and
active-state changes) and exposes no person summary at all.

The task list filters on `assignee_id` (above); there is deliberately no owner
filter and no "my tasks"/"unassigned" shortcut in v1 — roadmap 4.5 builds
"My tasks" on `assignee_id` plus the caller's own id.

### Task comments

Tasks carry flat, plain-text **comments** (roadmap 3.12, D20) in the
`task_comments` table (migration 20261118000001): one row per comment with a
body, timestamps and an optional author. The task reference cascades — deleting
a task removes its comments — and the author is a nullable user reference with
`ON DELETE SET NULL`, like D17's assignees: a deleted author leaves their
comments in place, rendered with `author: null`.

The body is plain text, not markdown or HTML: surrounding whitespace is
trimmed and the result must be 1–4000 characters (Unicode), interior newlines
kept. A comment's `created_at` equals `updated_at` until the body is first
edited; editing replaces the body in place, and re-submitting the stored body
is an idempotent no-op that leaves `updated_at` alone. Deletion is a hard
delete — no edit history is kept (D20).

The ownership rules live in `application::authz`, with the existence checks in
`application::task_comments::TaskCommentService`, not in the handlers:

- Any Staff or Admin may comment on any task; the acting user is recorded as
  the author.
- Only the **author** may edit a comment, whatever their role — a Staff or
  Admin who is not the author gets a 403.
- The **author or any Admin** may delete one; anyone else gets a 403.

The routes are `POST /api/tasks/{id}/comments` and
`PUT`/`DELETE /api/tasks/{id}/comments/{comment_id}` — Staff or Admin
(`EditAccess`) — plus `GET /api/tasks/{id}/comments`, open to any signed-in
role (`ViewAccess`). Create answers 201 with the new comment, update 200 with
the updated one, delete 204. The list is D16-paginated (above), ordered oldest
first so the thread reads top to bottom, and takes only `limit` and `offset`.
A comment that lives on another task is a 404 `comment_not_found` like an
unknown id, so its existence is not leaked; an unknown task is a 404 on every
route. Blank or over-long bodies are 400s.

As with assignees, the author renders as a **person summary** (`{id,
display_name, active}`, never the email) resolved in batch — one
`summaries_by_ids` call per response or page — and a deactivated author still
renders, flagged `active: false`.

Commenting touches nothing but the comment row (D20): the task's `updated_at`
and status are untouched, no snapshot trigger fires (D5) and no status
recomputation runs (3.13). There is deliberately no mention or notification
mechanism and no threading in v1 — comments are flat notes on a task.

## API documentation

The `interface` crate generates an OpenAPI 3 document from code annotations
(utoipa) and serves it alongside a Swagger UI, both outside the `/api` scope:

- Swagger UI: http://localhost:8080/api-docs/swagger-ui/
- Raw OpenAPI JSON: http://localhost:8080/api-docs/openapi.json

Under Docker compose the API is mapped to host port 3010, so use
http://localhost:3010/api-docs/swagger-ui/ there. All `/api/*` endpoints
(auth, goals, goal–milestone links, milestones, tasks, task relations, task
comments, dashboard, people, users, invites and SSO group rules) are documented; the
temporary
`/debug/*` routes are not. Protected endpoints declare the `session_cookie` security
scheme (the session cookie as an API key, registered by a `utoipa::Modify`
addon in `interface/src/openapi.rs`) so Swagger UI's Authorize button can
fill it in; a document test keeps every operation's security requirement and
401/403 responses in sync with the access rules (see "Authorization"). The
paginated list endpoints additionally document their paging and filter
parameters and their page schemas (`TaskPage`, `GoalPage`, `MilestonePage`);
see "List pagination, filtering and ordering".
