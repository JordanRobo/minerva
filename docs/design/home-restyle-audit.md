# Home restyle audit — `/dashboard` vs `home.html` prototype

Audit only. Comparing the live dashboard (`apps/web/src/routes/(app)/dashboard/+page.svelte`
— the Big Read board) against the proposed redesign `docs/design/prototypes/home.html`,
and both against `DESIGN.md`.

**Method.** Headless Chrome over CDP (`bun`, native WebSocket) read
`getComputedStyle` for matching selectors on the prototype frames and on the live
app, at **1280 and 480 px, light and dark** — page title, count line, the panel /
widget surfaces (radius / hairline / shadow), the headline bar and its 16 px fill,
the legend, the segmented thermometers, the manually-set rows (pen wash), the
mono foot, plus the prototype-only surfaces: widget head, rollup segments,
task rows, calendar cells, segmented control, arrange bar, size button, drawer,
mobile column handles and the header user chip. Prototype served from the static
copy on `:8788`; live app on the compose stack at `:3000` (logged-in admin).

**Comparison surface: `/dashboard`.** `/` 307s to `/goals`, but the prototype's
content — headline distance fill, four-dot legend, per-kind segmented
thermometers, manually-set list, mono stamp foot — is exactly the live
`/dashboard` page (it is also in the nav as "Dashboard", `src/lib/nav.ts`), so
`/dashboard` is the surface `home.html` evolves: the same Big Read content,
carved out of one panel into a named-widget grid, plus new widgets (My tasks,
Progress trend, Blocked tasks, Timeline calendar) and an Arrange mode.

**Scope guardrails.** No proposals for navigation, permissions or Bits UI usage.
Prototype CSS variables are mapped onto the existing `--minerva-*` tokens (no new
palette). Existing foundations are reused, never re-proposed (density token,
shadows, manual wash, StatusMark/HoldMark, Avatar, fills).

## How to read

- **Bucket A** — a shared token or shared-component matter; here mostly *verified
  reuse*: the prototype already matches foundations that exist live. Named
  component + file.
- **Bucket B** — page-level CSS only (`dashboard/+page.svelte` and its widgets).
- **Bucket C — drop** — the prototype shows something the API / roadmap do **not**
  support, or something that **conflicts with `DESIGN.md`** (line cited). Do not build.
- **Bucket D — new behaviour** — this prototype is **mostly D**: a personal
  widget dashboard (per-user layout persistence, Arrange mode, reorderable mobile
  column, My tasks, new widget aggregation). Each D names the backend / roadmap
  work it needs.

`tokens.css` already implements `DESIGN.md`; the prototype palette is byte-identical
to it (same `:root` as `goals.html`). Deltas below are therefore structural, not
chromatic.

## Prototype variables → live tokens

No new palette values; the whole prototype renders on existing tokens.

| prototype var (home.html `:root`) | light value | live token | status |
|---|---|---|---|
| `--ground` | `#e9ece5` | `--minerva-bg` | match |
| `--panel` | `#fbfcf9` | `--minerva-surface` | match |
| `--ink` | `#161a17` | `--minerva-fg` | match |
| `--slate` | `#55605a` | `--minerva-fg-muted` | match |
| `--accent` | `#2f7d5b` | `--minerva-accent` | match (riso green) |
| `--hairline` | ink 13% / paper 15% dark | `--minerva-border` | match |
| `--track` | ink 9% + panel | (row/ghost hover, hardcoded) | value exists, no token |
| `--pen` / `--pen-wash` | `#2c5aa0` / pen 10% + panel | `--minerva-manual` / `--minerva-manual-wash` | match (measured wash rows agree within tolerance) |
| `--at-risk` / `--off-track` | `#c1841a` / `#c0392b` | `--minerva-status-*` | match |
| `--shadow-panel` / `--shadow-float` | `0 1px 3px ink 6%` / `0 12px 32px ink 14%` | `--minerva-shadow-panel` / `--minerva-shadow-float` | match (measured on `.widget` / `.drawer`) |
| `--mono` / `--disp` | stacks | `--minerva-font-figures` / `--minerva-font-display` | match |
| grid gap `16px` | widget gap | `--minerva-space-4` | token exists |
| drawer width `400px` | Widgets drawer | — | new page-level dimension (B/D, no token needed) |

---

## Bucket A — shared token / component reuse (verified, no change)

Measured equal on both sides; anything adopting the prototype's language reuses
these as-is.

| # | element | prototype | live | reuse → file |
|---|---|---|---|---|
| A1 | header user chip | `.avatar` 30 px circle, `--accent` bg / panel ink, mono 12 initials | `ui/Avatar size=30` in the header popover/sheet trigger | **reuse `ui/Avatar.svelte` (24/30)** as-is. `shell/Header.svelte` |
| A2 | button density | `.btn` 36 px desktop / 44 px mobile, radius 10 | `--minerva-control-h` (36 ≥900 / 44) | match; new widget buttons (Arrange/Done) take the token. `ui/Button.svelte` |
| A3 | widget panel skin | `.widget` = panel + hairline + radius 10 + `0 1px 3px ink 6%` | `.board` uses the same recipe | reuse `--minerva-surface` + `--minerva-border` + `--minerva-radius` + `--minerva-shadow-panel`. `tokens.css` |
| A4 | headline fill / slim thermo | `.thermo--head` 16 px, `.thermo` 7 px pill, status-tinted bar | `.fill--head` / `.fill--slim` (16/7 px) | reuse `base.css .fill` family; do **not** fork a private thermo class |
| A5 | hand-set rows | `.hand-list li` pen-wash card + HoldMark + mono computed | `.mrow` manual wash + HoldMark + mono computed | reuse `--minerva-manual-wash` + `ui/HoldMark.svelte` |

## Bucket B — page-level CSS only

| # | element | prototype | live | change → file |
|---|---|---|---|---|
| B1 | panel head bar | every widget opens with a bordered head: pad `12 16`, `border-bottom`, Bricolage 15/700 h2 | one `.board` panel, no per-widget head | add the head bar pattern (same one the goals panels already use post-restyle). `dashboard/+page.svelte` |
| B2 | count line | mono 13/500 slate under the title: "2 goals · 4 milestones · 4 of your tasks" | none | new element; totals come from `GET /api/dashboard/summary` (`goals.total`, `milestones.total`) + the `assignee_id` task-page `total` (see D2). `dashboard/+page.svelte` |
| B3 | manually-set presentation | inset cards (pad 12, hairline, radius 10, wash) inside a "Manually set" widget | full-bleed wash rows in the board | card form is supported (`manually_set` carries everything); adopt the card only together with the widget grid (D1), else keep rows. `dashboard/+page.svelte` |
| B4 | helper copy line | `.hint` 12.5 px slate under lists ("Hand-set statuses stay until…") | none | new copy pattern, page-level. `dashboard/+page.svelte` |
| B5 | legend label colour | `.leg` **ink** | `.lg` **slate** | keep live slate — `DESIGN.md` L187 (Label = slate); prototype-side deviation. no change |
| B6 | computed copy | "computed: On Track" (colon) | "computed On Track" | keep live wording — the `DESIGN.md` L257 example has no colon. no change |

## Bucket C — drop

Unsupported by the API / roadmap, or a conflict with `DESIGN.md`. Evidence cited.

| # | prototype element | why drop | evidence |
|---|---|---|---|
| C1 | page title "Home" 32 px / 24 px mobile | `DESIGN.md` headline = 27 px desktop / 21 px mobile (L184) | `home.html` `.page-title` / `.frame-m .page-title`; keep `PageHeader` |
| C2 | Next commitment title 21 px | `DESIGN.md` L185 fixes the headline-bar title at Bricolage 700 **17 px**; live `.htitle` is 17 px | `.nc-title` 21px vs live `.htitle` 17px |
| C3 | Status rollup equal-width segments | `.segs i{flex:1}` draws **equal** pills (min 14 px, 12 px high); `DESIGN.md` L254 mandates segments whose width is the **true share** (min 6 px, 2 px seams) — the live `.thermo-bar` already implements the signature, so the widget is a worse duplicate of an existing element | `.segs` / `.segs i` vs `DESIGN.md` "Dashboard Big Read" L253–254 |
| C4 | sub-density controls | `.seg-b` / `.w-size` 28 px, `.cal-n` 32 px icon squares — `DESIGN.md` L200/L226: control height is the one density token (36 desktop) and **icon-only squares stay 44 px**; a 28 px class would be a new system size needing an owner token decision, not a page tweak | `home.html` `.seg-b{height:28px}`, `.cal-n{width:32px}` |
| C5 | `.wd-t` drawer toggle rows 36 px with eye icons inside buttons | the eye/eye-off glyph pair duplicates the pressed state visually only; no token conflict but the whole drawer rides on D1's per-user preferences — pointless without it; listed here so it is not built piecemeal | `.drawer`, `.wd-t` |

## Bucket D — new behaviour (this is most of the prototype)

| # | prototype element | what it needs | backend / roadmap work |
|---|---|---|---|
| D1 | **Widget grid + Arrange mode** — 12-col grid, drag grips, per-widget `Full/Half` size button, Widgets drawer (show/hide, hidden widgets "keep their arrangement"), "Reset to default" | per-user widget order / size / visibility persisted and reloaded | **not in the roadmap.** Decide storage: v1 localStorage (zero API, per browser only — no cross-device) or a real `user_preferences` (or `home_layout`) row + `GET`/`PUT /api/me/home-layout` endpoints (new migration, new handler, any-signed-in role). Either way a client layout state machine (order, size enum, visibility, dirty/Done, reset). Largest item; gate it behind its own roadmap step |
| D2 | **My tasks widget** (Overdue / Today / Upcoming / Blocked groups + the "N of your tasks" count) | current user id + own task page | **backend already supports it**: `GET /api/auth/me` returns `id`; `GET /api/tasks?assignee_id=<me>` filters by assignee (the `total` feeds the count line). Bucketing (overdue/today/upcoming) and the Blocked group (`is_blocked`) are client-side over the page. Missing only: the widget itself. No server "due bucket" filter exists — client grouping is fine at this scale |
| D3 | **Progress trend widget** (SVG area/line + "Off Track 0 → 1 in 30 days" caption) | per-day history | **data exists**: `GET /api/dashboard/trends` (default last 90 days; milestone points carry `average_percent_complete`, per-status counts feed the caption; no carry-forward — sparse days are real gaps, draw them honestly). Work is a hand-rolled SVG chart (no chart library in the app; adding one is a new dependency decision) + its reduced-motion / aria story |
| D4 | **Timeline calendar widget** (Month/Week/Day, prev/next, "Upcoming targets" list) | dated items across all kinds | **data exists but is composed**: `GET /api/dashboard/timeline` gives goal/milestone target dates; **tasks are not in the timeline response** — task events need `GET /api/tasks?target_after=&target_before=` (both filters exist) merged client-side. "Upcoming targets" = timeline rows with `target_after=today`. New widget + date-grid logic; no API change |
| D5 | **Blocked tasks widget** incl. "by <blocker title>" | blocked list + blocker names | `GET /api/tasks` carries `is_blocked` per row but there is **no blocked filter** — client-side filter across pages (cap pages or request a `blocked=true` filter). Blocker names are **not on the task response**: `GET /api/tasks/{id}/relations` per blocked task (N+1 reads; `related_task.title` exists) — acceptable at school scale, or add a batched blocker-names read later. Roadmap item |
| D6 | **Mobile single reorderable column** — per-widget up/down 44 px handle pairs in Arrange mode, single column order independent of desktop | same persistence as D1 + mobile reorder UI | rides entirely on D1 (order model must be per-breakpoint or shared-by-rule); handles are trivial once persistence exists |

### Account menu verdict

**This prototype does NOT contain an account menu.** The header carries a static
`.user-chip` only (30 px avatar + name, no trigger affordance, no popover frame)
— there is no Appearance / Density / Sign out anywhere in `home.html`. The one
"Reset to default" button lives in the Arrange bar and resets the **widget
layout**, not account settings (that is D1). The live app already ships the real
account popover + mobile sheet (`shell/Header.svelte`, `shell/UserSheet.svelte`)
including the theme pin (`DESIGN.md` L203), so nothing here needs porting; only
a "Reset layout" entry, **if** D1 lands, would belong in it.

---

## Proposed roadmap items (ordered)

1. **Home restyle of `/dashboard` (B only)** — widget-panel skin, bordered widget
   heads, count line, hint copy; keep the live Big Read exactly where the
   prototype deviates (C1–C3). No new endpoints, no behaviour.
2. **"My tasks" widget** — `GET /api/auth/me` + `GET /api/tasks?assignee_id=<me>`,
   client-side Overdue/Today/Upcoming/Blocked buckets; feeds the count line.
3. **Progress trend widget** — `GET /api/dashboard/trends` + a small hand-rolled
   SVG chart component (decision: keep hand-rolled, no chart dependency).
4. **Timeline calendar widget** — `GET /api/dashboard/timeline` +
   `GET /api/tasks?target_after=&target_before=` merged into Month/Week/Day views
   + Upcoming-targets list.
5. **Blocked tasks widget** — `is_blocked` client filter (or a new `blocked=true`
   query param if paging proves ugly); blocker names via per-task
   `GET /api/tasks/{id}/relations` (N+1 accepted, batch endpoint as a follow-up).
6. **Arrange mode + per-user layout persistence** (D1/D6) — first decision
   localStorage vs `GET`/`PUT /api/me/home-layout` (new table + endpoints); then
   order/size/visibility state, drag + mobile up/down handles, Reset to default,
   and the account-menu "Reset layout" entry.

## Appendix — extraction coverage & shortcuts

Surfaces captured (computed styles): prototype at 1280 + 480 light and 1280 dark
(all nine frames share the sheet; first-match selectors land on the default
frame, and arrange/drawer/handle selectors resolve in their frames), live
`/dashboard` at 1280/480 light **and** dark via emulated `prefers-color-scheme`.
Seed reads verified against the API: headline picks the dated AUDIT goal, one
manual row, footer stamp, `trends` returns a single day, `?assignee_id=<me>`
returns 0 tasks.

Deliberate shortcuts / limits:
- Prototype dark reads only at 1280 — colours are viewport-independent (same
  shortcut as the goals audit). The prototype's dark frames ship **no adjusted
  shadow** (`.dark .widget` measured the light ink-at-6% shadow); live dark
  shadows already use the foreground token — no action.
- The Widgets drawer, Week/Day calendar frames and the mobile Arrange frame have
  **no dark variants** in the prototype; their light measurements were used and
  dark is expected to follow the tokens.
- No loading / error / empty Home frames exist in the prototype; live states use
  the shared `PageSkeleton` / `ErrorState` / `EmptyState` unchanged.
- Seed gaps to know before trusting a live demo: **no seeded task is assigned to
  the signed-in admin** (My tasks renders empty) and the snapshot history is
  **one day deep** (the trend widget would show a single point) — the seed lacks
  these, nothing was faked.
- The `.userchip` wrapper measured `font-size:16px` (wrapper, not the 13px name
  span `DESIGN.md` L241 specifies) — not pursued; chip typography is out of this
  prototype's scope (no account-menu frames).
- Prototype frames are fixed-width `<figure>`s; the 480 runs confirm the
  `.frame-m` overrides (24 px title, 44 px buttons/handles), not app reflow.
