# Web app

Map of `apps/web`: route groups, shared components and the interaction
patterns every screen reuses. SvelteKit 3 / Svelte 5 (runes), built with
adapter-bun (`bun run --bun build` → `bun ./build`). The screen-by-screen
behaviour (states, validation, focus, announcements) lives in
[docs/architecture.md](architecture.md), "Web app structure" — this page is
the index, not a second copy. Bits UI is the headless layer for every
interactive primitive (D18); see [docs/ui-bits-migration.md](ui-bits-migration.md).
Styling uses only the `--minerva-*` tokens from `src/lib/styles/tokens.css`
(`DESIGN.md` is the design reference).

## Route groups

### `(app)` — signed-in shell

- `(app)/+layout.server.ts` — auth guard; signed-out requests 303 to
  `/login?next=…`, an API 502 propagates. `(app)/+layout.svelte` composes
  the shell (`Header`, `NavRow`, `TabBar`, `UserSheet`, `ThemeToggle`,
  `Wordmark` in `lib/components/shell/`); one breakpoint at 900px.
- Nav items in `lib/nav.ts`: Dashboard, Goals, Milestones, Tasks, My tasks,
  plus the Admin entry rendered for admins only. `/` 307s to `/goals`;
  `/admin` 307s to `/admin/people`.
- Unknown signed-in paths 404 in-shell via `(app)/[...unmatched]`; both
  error boundaries render the shared `states/RouteError`.
- `/dashboard` and `/my-tasks` are PageHeader + EmptyState placeholders
  (roadmap M5 and 4.5).
- `/dev/components` — dev-only component gallery (404 outside dev).

### `(app)/goals`

List (`/goals`): read-only browser-fetched table, debounced search,
effective-status filter, Show more, HoldMark/row tint/"computed <Label>" on
manual rows, Milestones count + Progress columns from the 3.17 rollups.
Detail (`/goals/{id}`): read-only for every role — headline progress fill
bar, Details `<dl>`, description, `goals/LinkedMilestonesPanel`. Write path
(edit roles, 4.4 steps 4–6): Add goal SidePanel, inline Edit (direct `PUT`,
three fields only), immediate-save owner Select, link/unlink milestones
Combobox, delete ConfirmDialog landing on `/goals` with a flash Banner.
Status row carries `ui/StatusOverrideControl` (4.4 step 3). Close/reopen UI
lands with 4.8.

### `(app)/milestones`

List and detail mirror the goals shape (4.3): table with search/filter/Show
more, detail with `milestones/LinkedTasksPanel` and
`milestones/LinkedGoalsPanel`, `ui/StatusOverrideControl`, owner Select.
Write path (4.7): `milestones/AddMilestonePanel`, inline Edit (direct `PUT`,
three fields only), delete ConfirmDialog with FK-verified consequences and
flash Banner.

### `(app)/tasks`

- Board (`/tasks`, 4.1): four status columns in the shared default order,
  Blocked badge while blocked and not Done, Bits UI Tabs below 900px; edit
  roles move cards by per-card Move menu or svelte-dnd-action drag
  (≥900px only) through one optimistic `PATCH /api/tasks/{id}/status`
  routine with exact rollback and a blocked-task confirm; "Add task" opens
  `board/AddTaskPanel` (4.6).
- Detail (`/tasks/{id}`, 4.2): Details `<dl>` + description; Edit mode for
  edit roles (full-replacement `PUT` carrying a freshly read status);
  immediate-save status/assignee pickers in view mode;
  `tasks/RelationPanel` and `tasks/CommentPanel` as separately-fetched
  panels.

### `(app)/admin` — admin area

Guarded by `(app)/admin/+layout.server.ts` (403 in-shell for non-admins);
sub-nav People / Invitations / Single sign-on (`adminSections` in
`lib/nav.ts`).

- `/admin/people` — `GET /api/users`; role change behind a confirm dialog,
  deactivate/reactivate, show-once password-reset link (`ui/LinkDialog`).
- `/admin/invitations` — create / re-issue / revoke invites; the one-time
  link shown once in a `ui/LinkDialog`.
- `/admin/sso` — group-to-role rules (2.7): add/edit/delete with first-rule
  and last-rule confirmations and a plain-language help section.

### `(auth)` — signed-out screens

Shell-less `BareLayout` (6.4). `/login` is driven by
`GET /api/auth/providers` (password form only with a `credentials`
provider, one button per redirect provider; no public signup, D1);
`/accept-invite` and `/reset-password` are `?token` pages (`no-store` +
`no-referrer`, tokens/inspect on mount). All requests are same-origin
browser fetches so the rate limiter keys the real client IP. Detail in
[docs/architecture.md](architecture.md), "Auth screens"; `next` values go
through `safeNext` (`lib/safe-redirect.ts`) and SSO failure wording through
`lib/auth-errors.ts`.

## Shared components

- `lib/components/ui/` — Button, PageHeader, Banner, Skeleton, PageSkeleton,
  Input, Field, PasswordInput, Select, Textarea, Combobox, FormAlert,
  ConfirmDialog (destructive confirm that refuses to close while busy),
  LinkDialog (show-once link with copy), SidePanel (right-edge sheet on
  Dialog), StatusMark (Status Square & Label — solid status square beside an
  ink small-caps label, never coloured text), HoldMark (amber "set by hand"
  square), Avatar (initials chip), StatusOverrideControl.
- `lib/components/states/` — StateCard, EmptyState, ErrorState,
  AccessDenied, RouteError.
- Feature panels: `board/` (BoardColumn, AddTaskPanel), `tasks/`
  (RelationPanel, CommentPanel), `milestones/` (LinkedTasksPanel,
  LinkedGoalsPanel, AddMilestonePanel), `goals/` (LinkedMilestonesPanel,
  AddGoalPanel).
- `shell/` — BareLayout, Header, NavRow, TabBar, UserSheet, ThemeToggle,
  Wordmark; icons in `lib/components/icons/`.

## Interaction patterns

- Every screen fetches in the browser through `apiRequest`/`postJson`
  (`lib/api.ts`) behind a generation counter, so a stale response is dropped
  and client navigation never shows the previous entity.
- Each panel fetches separately with its own loading/error/empty states: a
  failed panel never fails the page.
- Optimistic moves with exact rollback (`lib/task-move.ts`); failures
  restore the previous state precisely.
- One request in flight per writer; page writers interlock through
  bindable `busy` props.
- Owner/assignee are immediate-save Selects with rollback and a
  people-list refresh on `user_not_found`/`user_deactivated`.
- Dirty forms veto close/navigation through the shared ConfirmDialog; a
  full-page leave raises the browser prompt (`beforeNavigate` type `leave`).
- Failures land as ONE plain-language message (the `*-form.ts` /
  `*-error-message` helpers; 429 phrased in whole minutes) — never a raw
  error code.
- Successes announce in `aria-live="polite"` regions.
- Deletes land on the list page with a one-shot flash Banner handed over via
  `goto` `state` and dropped from `history.state` at mount.
- Manual overrides are marked everywhere: HoldMark, row tint and the
  "computed <Label>" sentence; `can()` in `lib/permissions.ts` only hides
  controls (the server enforces every permission).
