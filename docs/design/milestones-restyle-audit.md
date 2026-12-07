# Milestones restyle audit — `/milestones` + `/milestones/{id}` vs `milestones.html` prototype

AUDIT ONLY. Comparing the live milestone pages (`apps/web` — the Big Read world,
roadmap 4.3 / 4.7) against the proposed redesign
`docs/design/prototypes/milestones.html` (12 frames: list, detail, Add drawer,
edit mode, delete dialog, a two-goal detail; Desktop 1280 and Mobile 480 bands),
and both against `DESIGN.md`. This page family sits **after** the goals restyle:
every shared foundation that audit proposed (density token, shadow/wash tokens,
StatusMark 11 px, `ui/Avatar`) is already shipped, which shapes everything below.

**Method.** Headless Chrome over CDP (`bun`, native WebSocket) read
`getComputedStyle` for matching selectors on the prototype frames and on the
live app, at **1280 and 480 px, light and dark** — page title, count line,
search/picker/primary button, table rows + manual row + computed text, progress
fills, status/hold marks, avatars, detail grid and panels, the Details meta rows,
the delete affordance, the linked-task/goal rows, and the mobile card list.
Prototype served from a static copy on `:8788`; live app on the compose stack at
`:3000` (admin login, seed milestone `AUDIT Gamma Manual` as the detail page).

**Scope guardrails.** No proposals for navigation, permissions or Bits UI
usage; live controls/behaviour are kept as reference. Prototype CSS variables
are mapped onto the existing `--minerva-*` tokens (no new palette). Shared
foundations that already exist are **not re-proposed** — page-level adoption of
them is bucket B.

## How to read

- **Bucket A** — a shared token or shared-component change (fix lives in
  `tokens.css` or a `ui/` component and ripples out).
- **Bucket B** — page-level CSS/markup only (`milestones/+page.svelte`,
  `milestones/[id]/+page.svelte`, `milestones/LinkedTasksPanel.svelte`,
  `milestones/LinkedGoalsPanel.svelte`).
- **Bucket C — drop** — conflicts with `DESIGN.md` (line cited) or shows data
  the API does not provide (missing field cited). Do not build.
- **Bucket D — new behaviour** — not styling: new controls/filters/endpoints.
  Names the roadmap work. Not restyle scope.

## Prototype variables → live tokens

The prototype palette is byte-identical to `tokens.css` — same values as the
goals prototype (`--ground #e9ece5`, `--accent #2f7d5b`, `--pen #2c5aa0`,
mono/display stacks). Everything it references already has a token home; unlike
the goals audit, **nothing needs defining**.

| prototype var (`milestones.html` `:root`) | light value | live token | status |
|---|---|---|---|
| `--ground` / `--panel` / `--ink` / `--slate` | `#e9ece5` / `#fbfcf9` / `#161a17` / `#55605a` | `--minerva-bg` / `--minerva-surface` / `--minerva-fg` / `--minerva-fg-muted` | match |
| `--accent` / `--accent-hover` | `#2f7d5b` / ink-mix | `--minerva-accent` / Button hover | match |
| `--hairline` | ink 13% | `--minerva-border` | match |
| `--track` | ink 9% + panel | `.fill` track / row hover (hardcoded `color-mix`) | value exists, no token |
| `--pen` / `--pen-wash` | `#2c5aa0` / pen 10% | `--minerva-manual` / `--minerva-manual-wash` (+dark) | match (wash shipped by the goals audit) |
| `--at-risk` / `--off-track` / `--error-text` | `#c1841a` / `#c0392b` | status tokens / `--minerva-error-text` | match |
| `--shadow-panel` / `--shadow-float` | `0 1px 3px ink 6%` / `0 12px 32px ink 14%` | `--minerva-shadow-panel` / `--minerva-shadow-float` | match (shipped by the goals audit) |
| `--mono` / `--disp` | stacks | `--minerva-font-figures` / `--minerva-font-display` | match |

Measured colour micro-deltas between proto and live washes/track (e.g.
`rgb(228,235,246)` vs `rgb(230,236,240)`) are srgb-vs-oklch mixing of the *same*
10 %/13 % pen formula — treated as matches, not deltas (appendix).

---

## Bucket A — shared token / component changes

**None.** Every foundation this prototype leans on already shipped — verified
by measurement, not assumption:

- `--minerva-control-h` 36 px ≥900 / 44 px below: live search, picker,
  Edit/Delete buttons all measured 36 px @1280 and 44 px @480, exactly the
  proto's `h36`/`h44` scheme.
- `--minerva-shadow-panel` / `--minerva-manual-wash` (+dark): live manual rows
  and detail panels already render them (the list `.table-card` just does not
  use the shadow yet — B1).
- `ui/StatusMark` (10 px dot + 11 px/600/ls .08em ink label, line-height 1) and
  `ui/HoldMark` (20×8 pen stroke): live matches the proto marks exactly.
- `ui/Avatar` 24/30 px accent circles with on-accent mono initials: matches the
  proto's `.owner .avatar` (24 px) and header `.avatar` (30 px) to the pixel —
  it is only *unused* on the milestone pages (B5/B10).
- `base.css .fill`/`.fill--slim` 7 px + `.prog` mono figure pair: matches the
  proto's `.thermo`/`.thermo-pair`.

So this restyle consumes components; it does not extend the system.

## Bucket B — page-level CSS / markup only

| # | element | prototype | live (measured/source) | change → file |
|---|---|---|---|---|
| B1 | list table card | `box-shadow: var(--shadow-panel)` | `.table-card` measured `boxShadow: none` | add `--minerva-shadow-panel` (token exists; goals list already did exactly this). `milestones/+page.svelte` |
| B2 | list row density | `td` pad `8 12`, row height 44, hover `--track` | `td` pad `14 16`, no row hover | pad → `8 12` on the 44 px rows; mirror the applied goals-list density. `milestones/+page.svelte` |
| B3 | count line | mono 13/500 slate, 8 px under the title | `.count` mono (`.fig`) 13/400 slate above the table | weight 500 + move under the `PageHeader`; **keep the text to "N milestones"** (the extra segments are C1). `milestones/+page.svelte` |
| B4 | "computed" text | mono 12/500 slate | 11.5 px/400 **sans** (list + Goals panel) | `.fig` + 12/500 — the applied goals B4 pattern. `milestones/+page.svelte` + `LinkedGoalsPanel.svelte` |
| B5 | owner avatar | 24 px accent circle beside the owner name in the list owner cell and each task row | plain text (`personLabel`); `ui/Avatar` shipped and unused here | render existing `ui/Avatar` 24 beside the name (decorative, name stays). `milestones/+page.svelte`, `LinkedTasksPanel.svelte` |
| B6 | panel chrome | bordered head bar (`12 16` pad, hairline bottom, body pad 16) on Description / Linked tasks / Linked goals / Details | uniform pad-20 blocks, heading inline | bordered head + inset body — mirror the panel head the goals restyle already applied to `LinkedMilestonesPanel`. `[id]/+page.svelte` + both panels |
| B7 | panel row rhythm | task rows full-bleed `10 16` with hairline dividers; mono 12.5 due date; goal rows `12 16` hairline | `li` rows in a pad-20 block, gap-only rhythm, 13 px sans meta | full-bleed hairline rows + mono dates (keep the slate-text status/assignee words — see C9). `LinkedTasksPanel.svelte` + `LinkedGoalsPanel.svelte` |
| B8 | detail header strip | status dot+label + mono "computed: <Label>" directly under the title; mobile adds a full-width Edit + Delete action row there | status lives only inside Details (`.row.manual` + hold sentence); Edit in header, Delete at Details foot | move the status line (+computed, manual case) into a header strip — data-supported (`status`, `status_source`, `automatic_status` on `MilestoneResponse`); the goals page ships the same handset-strip pattern. ⚠ layout/priority call; keep one Delete affordance (header row on mobile only if the Details-foot one moves, not duplicates). `[id]/+page.svelte` |
| B9 | Details meta rows | label-left / value-right rows, `9 0` pad, hairline dividers; values 12.5 mono | `<dt>` above `<dd>`, no rules, dt tracking .08em, values 14.5 | switch to the ruled row form; **keep the house uppercase `dt`** (the proto's plain-sans labels deviate) and sync tracking to .1em (goals B9). `[id]/+page.svelte` |
| B10 | mobile list cards | designed card: surface, pad 14, radius 10, `--shadow-panel`, gap 10; title + status top, thermo, owner + "Target <date>" row, computed line below | converted `<tr>` (border + radius, pad `6 4`, `::before` labels) | restyle `<900` to the applied goals card pattern; **use the 7 px `.fill--slim`, not the proto's 12 px** — DESIGN.md:254 pins milestone rows to 7 px. `milestones/+page.svelte` |
| B11 | detail grid gap | `minmax(0,1fr) 320px` gap **20** | same columns measured `816px 320px`, gap **16** | gap 16 → 20. Column arrangement and the details-first mobile order already match. `[id]/+page.svelte` |
| B12 | description text | 15 px / 1.65 | 16 px / 1.6 | 15/1.65 in the Description panel. minor. `[id]/+page.svelte` |

## Bucket C — drop

Unsupported by the API / `DESIGN.md`, or a conflict with the shipped system.
Evidence cited.

| # | prototype element | why drop | evidence |
|---|---|---|---|
| C1 | count line **"· N shown · N set by hand"** | the list envelope is `{items, total, limit, offset}` — no manual-count aggregate; a per-row derivation only sees the loaded page and would change under Show more. The manual count exists solely on `/api/dashboard/summary` (a separate call, outside the list pattern). Goals-audit C4 set the precedent | `Milestones.md` GET `/api/milestones` 200 schema; `milestones.html:248` |
| C2 | search placeholder **"Milestone or owner"** | the `q` filter is a "case-insensitive substring match on the milestone **title**" | `milestones.md` GET `/api/milestones` `q` description; `milestones.html:252` |
| C3 | titles **32 / 34 / 24 px** | `DESIGN.md` Headline = 27 px desktop / 21 px mobile; live PageHeader measured 27/21 — keep it | `DESIGN.md:184`, `:263` |
| C4 | **visible** uppercase table headers | `DESIGN.md`: "Tables are semantic with visually hidden headers and stack into labelled cards below 900px" — live `.vh` is house | `DESIGN.md:198` |
| C5 | toolbar primary label **14/700** | `DESIGN.md`: primary block label at 18 px+ (live measured 18/500) | `DESIGN.md:227`, `:275` |
| C6 | text inputs at **14 px** | `DESIGN.md` inputs take 15 px text (live measured 15) | `DESIGN.md:233` |
| C7 | Add-milestone drawer **without a Description field** | the shipped create path (roadmap 4.7 step 1) carries description and the API accepts it; dropping it is a feature regression, not a restyle | `milestones.md` `CreateMilestoneRequest.description`; `AddMilestonePanel.svelte` |
| C8 | Add drawer **Target date marked required** | `target_date` is nullable by design — an undated milestone is a real state with a defined automatic status (D19) | `milestones.md` `CreateMilestoneRequest.target_date: string \| null` |
| C9 | task rows drawn as **dot+label status / uppercase pill "Blocked" badge** | `ui/StatusMark` encodes only goal/milestone statuses; task-state words stay in the slate sans and the Blocked badge stays neutral icon+text (4.1), as the board and this panel already do — the pill is chip vocabulary for word content | `DESIGN.md:190`, `:260`; `ui/StatusMark.svelte` |
| C10 | **"Team"** desktop tab / **"More"** mobile tab | navigation change (excluded); not in `nav.ts` (live: Dashboard, Goals, Milestones, Tasks, My tasks, Admin). The 64 px bottom tab bar itself already ships and matches the proto — only the tab set diverges | `nav.ts`; `DESIGN.md:196`, `:243` |
| C11 | **danger button vocabulary** — solid-red dialog confirm and error-tinted outline "Delete milestone" | no such button exists in `DESIGN.md` or the Button variants; deletion already runs through the shared `Button` (secondary) + `ConfirmDialog`, verified and worded. Introducing red buttons is a new system pattern, out of restyle scope | `DESIGN.md` Components (`:226` ff.); shipped `ConfirmDialog` |
| C12 | separate **breadcrumb row** above the title | duplicates the shipped PageHeader secondary "← Milestones" affordance — two back routes per detail page; the goals/task details both use the header pattern | `[id]/+page.svelte` secondary; shipped across details |
| C13 | **HoldMark moved next to the status dot** (in-status-cell) | the Hand-Set Rule places the HoldMark stroke **before the title** — live is already compliant; the move would also collide with the dot+label signature | `DESIGN.md:257`, `:171` |

## Bucket D — new behaviour (not styling)

| # | prototype element | what it implies |
|---|---|---|
| D1 | **"Link goal"** control on the milestone detail (panel-head ghost + mobile footer) | New UI only — the backend fully exists (`PUT`/`DELETE` `/api/goals/{goal_id}/milestones/{milestone_id}`, idempotent 204; `GET /api/milestones/{id}/goals`). This is the deliberate mirror-side deferral of goals step 5 (roadmap "Future releases"). Work = port the step-5 LinkedMilestonesPanel control pattern here; zero endpoint work. |
| D2 | **"Link task"** control on the milestone detail | No link endpoint exists: task↔milestone is set only via `milestone_id` in `POST`/`PUT /api/tasks/{id}` (full-row PUT). Needs either a read-modify-write of every other field (racy — the reason single-column writers exist) or a new dedicated writer (`PUT /api/tasks/{id}/milestone`, the `/assignee` precedent) + panel UI. Backend work. |
| D3 | **"Add task" button** in the empty Linked-tasks row | New create control on this page; `POST /api/tasks` already accepts `milestone_id`, so data-supported, but it is new behaviour (entry point + form), e.g. reusing the board's AddTaskPanel pre-set to the milestone. |
| D4 | Add-drawer **"Linked goal" picker at creation** | Create body carries no goal link (`CreateMilestoneRequest` = title/description/target_date/owner_id). Either a second call after POST (UI) or a create-with-link API change — belongs with D1, not with the drawer restyle. |

---

## Appendix — extraction coverage & shortcuts

**Runs.** `bun scripts/design-audit/extract.mjs` against the live Chrome on
`:9244`. Prototype: full sheet at 1280 viewport, light, plus `.dark `-prefixed
selector variants for dark (the prototype has no `prefers-color-scheme`; dark
frames carry a `.dark` ancestor class — list, detail, and both mobile frames
have `.dark` variants; the Add-drawer, edit-mode, delete-dialog and two-goal
frames ship **light only**, so proto-dark equals light there). Mobile proto
spec run at a 480 viewport over the fixed-width `.frame-m` bands (frames are
authored width, read once — the goals-audit convention). Live: list at 1280/480
light + 1280 dark, detail at 1280/480 light + 1280 dark (`--login`, `--scheme
dark`, wait selectors `.table-card` / `.delete-zone`). Specs:
`spec-ms-proto(-dark).json`, `spec-ms-proto-detail(-dark).json`,
`spec-ms-proto-mobile.json`, `spec-ms-live.json`, `spec-ms-live-detail.json`.

**Data gaps (not faked).** The seeded detail milestone `AUDIT Gamma Manual`
(`3fbac8a3-…`) has **no linked tasks and no linked goals**, so on the live
detail the Progress fill (`.fill--slim` → the "No tasks yet" text renders
instead), `.task-link`, `.task-status`, `.badge` and `.goal-title` measured
MISSING; those live values come from the panel sources (14.5 px underlined link,
13 px slate meta, neutral text badge) and the task/goal-row deltas are argued
from source + prototype markup rather than measurement. The list page did carry
a manual row (`tr.manual` wash measured) and slim fills.

**Other notes.**
- The prototype contains **no account menu**: all 12 frames show a static
  user chip (avatar + name; name hidden at 480) — zero occurrences of
  Appearance / Density / Reset layout / Sign out. Nothing to port or drop for
  this prototype; the live header's Popover/UserSheet is unaffected.
- Colour spaces differ (proto mixes in srgb, tokens in oklch): manual wash and
  track deltas of a few RGB points are the same formula, treated as matches.
  Dark shadows: the proto dark frames reuse the light ink-6% shadow; live dark
  correctly uses the foreground token (the accepted goals deviation).
- The prototype's list spec first-match labels `panel`/`taskRow`/`badge` land on
  the detail frames (the list frames contain none); mobile `.m-card` dark values
  were not separately extracted (dark wash comes from the token table above).
- Overlays (Add drawer, edit mode, delete dialog) were compared from prototype
  markup and component sources — the harness has no click primitive.
- Live dark reads use element computed colours under the cleared theme pin
  (custom-property re-reads are unreliable under scheme emulation).
