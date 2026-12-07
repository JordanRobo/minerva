# Goals restyle audit — `/goals` + `/goals/{id}` vs `goals.html` prototype

Originally audit-only; **applied 2026-12-07 on `feat/ui-goals-restyle`** — see
"Applied" at the end for what landed and the documented deviations.
Comparing the live **roadmap 4.4** goals pages (`apps/web` — the Big Read world)
against the proposed redesign `docs/design/prototypes/goals.html`, and both
against `DESIGN.md`.

**Method.** Headless Chrome over CDP (`bun`, native WebSocket) read
`getComputedStyle` for matching selectors on the prototype frames and on the live
app, at **1280 and 480 px, light and dark** — page title, toolbar controls,
table header/rows, status mark + hand-set row, progress fills (heights / radii /
fill colours), panels, the detail grid, the handset strip, milestone rows, and
the empty / loading / error states. Prototype served from a static copy on
`:8788`; live app on the compose stack at `:3000`.

**Scope guardrails.** No proposals for navigation, behaviour, Bits UI usage, or
permissions. Prototype CSS variables are mapped onto the existing
`--minerva-*` tokens (no new palette). The 36 px desktop control height is
recorded **only as a density-token proposal**, not a per-page tweak.

## How to read

- **Bucket A** — a shared token or shared-component change (the fix lives in
  `tokens.css` or a `ui/` component and ripples out). Named component + change.
- **Bucket B** — page-level CSS only (`goals/+page.svelte`,
  `goals/[id]/+page.svelte`, `goals/LinkedMilestonesPanel.svelte`).
- **Bucket C — drop** — the prototype shows something the API / roadmap do **not**
  support, or something that **conflicts with `DESIGN.md`**. Do not build.

`tokens.css` already implements `DESIGN.md` (palette, radii 10/pill,
`--minerva-control-h: 44px`). The palette deltas below are therefore mostly "the
prototype deviates from the token system" — each is either adopted as a token
change (A) or dropped (C).

## Prototype variables → live tokens

The prototype palette is byte-identical to `tokens.css`; nothing needs
re-definition. Two values are used by the prototype but have **no token home**
(see A2 / A3); one is a density proposal (A1).

| prototype var (goals.html `:root`) | light value | live token | status |
|---|---|---|---|
| `--ground` | `#e9ece5` | `--minerva-bg` | match |
| `--panel` | `#fbfcf9` | `--minerva-surface` | match |
| `--ink` | `#161a17` | `--minerva-fg` | match |
| `--slate` | `#55605a` | `--minerva-fg-muted` | match |
| `--accent` | `#2f7d5b` | `--minerva-accent` | match (riso green) |
| `--accent-hover` | `ink 18% + green` | Button hover (hardcoded) | match |
| `--hairline` | `ink 13% / transparent` | `--minerva-border` | match |
| `--track` | `ink 9% + panel` | (row/ghost hover, hardcoded) | value exists, no token |
| `--pen` | `#2c5aa0` | `--minerva-manual` | match (pen-blue = hand-set) |
| `--pen-wash` | `pen 10% + panel` | — | **no token** → A3 |
| `--at-risk` | `#c1841a` | `--minerva-status-at-risk` | match |
| `--off-track` | `#c0392b` | `--minerva-status-off-track` | match |
| `--error-text` | `#c0392b` | `--minerva-error-text` | match |
| `--shadow-panel` | `0 1px 3px ink 6%` | (detail `.panel` hardcodes) | **no token** → A2 |
| `--shadow-float` | `0 12px 32px ink 14%` | (overlays hardcode) | **no token** → A2 |
| `--mono` | mono stack | `--minerva-font-figures` | match |
| `--disp` | display stack | `--minerva-font-display` | match |

---

## Bucket A — shared token / component changes

| # | element | prototype | live (roadmap 4.4) | change → file |
|---|---|---|---|---|
| A1 | **control height — density proposal** | 36 px desktop: search/picker/btn `h36`, pad `0 12`/`0 16`, 14/500 (btn 14/700); 44 px mobile | `--minerva-control-h: 44px` everywhere (minH 44) | **PROPOSE** a desktop density token (`--minerva-control-h` = 36 desktop / 44 mobile). `tokens.css` + `Button`, `Input`, `Select`, `Combobox`, `base.css`. ⚠ `DESIGN.md` currently mandates 44 px — needs owner sign-off **and** a `DESIGN.md` edit. Not a per-page change. See C8 for the label-size fork. |
| A2 | **shadow tokens** | `--shadow-panel 0 1px 3px ink 6%`, `--shadow-float 0 12px 32px ink 14%` (DESIGN "two-entry shadow vocabulary") | detail `.panel` hardcodes `0 1px 3px 6%`; list `.table-card`, state card, overlays hardcode or none | Add `--minerva-shadow-panel` + `--minerva-shadow-float` to `tokens.css`; point existing hardcoded shadows at them (per-site application is B). |
| A3 | **manual-wash token** | `--pen-wash = pen 10% + panel` (light), pen 13% (dark) | four divergent `color-mix(… --minerva-manual 13%, transparent)` calls (goals list `tr.manual`, detail `.row.manual`, panel rows) | Add `--minerva-manual-wash` (+ dark variant) to `tokens.css`; this is the hand-set signature, so give it one home instead of four drifting `color-mix()`s. |
| A4 | **StatusMark label** | 11 / 600 / line-height 1 / ls .08em | 11.5 px / 600 / ls .08em, `line-height` ~2 | `ui/StatusMark.svelte`: 11 px, `line-height: 1`. Minor. |
| A5 | **owner avatar (new)** | 24 px circle, `--accent` bg / `--on-accent` ink, initials, mono ~10 px — in the list owner cell, the detail owner picker, and mobile cards | none (owner is plain text / a Select with no chip) | New `ui/Avatar.svelte` (initials from `owner.display_name`; deactivated styling TBD). Shared: reused by list + detail + panel. |

## Bucket B — page-level CSS only

| # | element | prototype | live (roadmap 4.4) | change → file |
|---|---|---|---|---|
| B1 | list table card | shadow `0 1px 3px ink 6%` | `.table-card` has **no** shadow | add `--minerva-shadow-panel` (A2). `goals/+page.svelte` `.table-card` |
| B2 | list row density | `td` pad `8 12`, row content 44 | `td` pad `14 16`, row h≈52 | `td` pad → `8 12`; coupled to A1. `goals/+page.svelte` + `LinkedMilestonesPanel.svelte` |
| B3 | count line | mono 13 / 500 slate, under the title | `.count` 13 / 400 slate above the table | restyle `.count` to mono. **Keep the text to "N goals" only** — the at-risk / term parts are C. `goals/+page.svelte` |
| B4 | "computed" text | mono 12 / 500 slate | `.computed` 11.5 / 400 **sans** | mono 12/500 in list + panel. `goals/+page.svelte` + `LinkedMilestonesPanel.svelte` (a shared helper would be cleaner) |
| B5 | detail grid | `minmax(0,1fr) 330px` gap 20; Milestones panel in the **main** column, Description + Details in the **right** column; mobile order → Details **last** | `minmax(0,1fr) 320px` gap 16; Description top + Milestones below (left), Details right; mobile Details **first** | column 320→330, gap 16→20. ⚠ the column re-arrangement + the mobile Details-last reorder is a **layout / priority decision**, not pure CSS — owner call. `goals/[id]/+page.svelte` |
| B6 | handset strip | full-width pen-wash strip above the grid: "Manually set to **<status>** · computed: <auto>" + inline Return-to-computed / Set-by-hand | manual state shown *inside* Details `.row.manual` (wash + "Set by hand. The computed status is …") with `StatusOverrideControl` below | move the explanation + control into a dedicated top strip. Data-supported (`status`, `status_source`, `automatic_status` are all on `GoalResponse`). ⚠ layout decision. `goals/[id]/+page.svelte` (reuse `StatusOverrideControl`) |
| B7 | panel head | bordered head bar (pad `12 16`, border-bottom) with inline count + a compact head action | single pad-20 head, inline count, add-form *below* the heading | head bar + inline count; head-action size follows A1. `LinkedMilestonesPanel.svelte` + detail panels |
| B8 | mobile list cards | designed card: surface, pad 14, radius 10, `--shadow-panel`, column gap 10; title+status top, meta row, computed line | live is a converted `<tr>` (border + radius, pad `6 4`, mb 12, `::before` labels) | restyle `<900` to the card pattern. **No fills / no milestone count** in the card — those are C. `goals/+page.svelte` |
| B9 | micro-label tracking | `.eyebrow` ls `.1em` uppercase 11/600 | detail `.row dt` ls `.08em` | `dt` letter-spacing → `.10em`. minor. `goals/[id]/+page.svelte` |
| B10 | linked-milestone fill | slim thermo fill beside the row meta | progress is **text only** ("X of Y tasks – Z%") | add a fill beside the text — milestones **do** carry `task_counts` + `percent_complete` (supported). Reuse `base.css .fill--slim` (7 px). `LinkedMilestonesPanel.svelte` |

## Bucket C — drop

Unsupported by the API / roadmap, or a conflict with `DESIGN.md`. Evidence cited.

| # | prototype element | why drop | evidence |
|---|---|---|---|
| C1 | goal list **Progress** column (thermo) | no goal-level progress — `GoalResponse` has no `percent_complete` / `task_counts`; **D21** = no goal progress row | `server/interface/src/goals.rs` `GoalResponse`; `goals.html:251` `<th>Progress` |
| C2 | goal detail **"The fill"** headline thermo (16 px) | same; also the *only* consumer of a 16 px fill, so no 16 px variant is ever needed | `goals.html:304`; `GoalResponse` |
| C3 | goal list **"Milestones"** count column | `GoalResponse` exposes no linked-milestone count (per-row would be N queries) | `goals.html:251` `class="c-miles"`; `GoalResponse` |
| C4 | count line **"· N at risk"** | the list endpoint returns only its page total; there is no per-status aggregate on it (`/api/dashboard/summary` is a separate call, out of the list pattern) | `goals.html:236` |
| C5 | **"term 2026–27"** label | no term / semester concept in the schema or roadmap | `goals.html:236` |
| C6 | **owner search** (placeholder "Goal or owner") | the goal `q` filter matches the **title only** | `goal_repository.rs` (`q: … substring match on the title`); `goals.html:241` |
| C7 | big titles — list 32 px / detail 34 px / mobile 24 px | `DESIGN.md` headline = 27 px (21 px mobile) | `goals.html` `.page-title` / `.detail-title`; keep `PageHeader` |
| C8 | toolbar primary label 14 / 700 | `DESIGN.md` "primary button label 18 px+" | keep 18 px; if A1 density is adopted, resolve the label size as one decision |
| C9 | **visible** table headers (10.5/600 uppercase) | `DESIGN.md` Layout prose: visually-hidden headers; also diverges from the milestones list | keep `.vh`; `goals.html:250` |
| C10 | empty-state **hand-mark glyph** | `HoldMark` is the reserved amber "set by hand" mark; decorating an empty state with it conflicts | keep `inbox` icon; `goals.html` `.state-wrap svg` |
| C11 | error-state **off-track status dot** + "Connection lost" | status dots carry status semantics; reusing off-track red for a connection error conflates the vocabulary | keep `ErrorState` alert icon; `goals.html:619` |
| C12 | error-state **"Report a problem"** secondary action | no feedback mechanism exists (roadmap 7.x at the earliest) | `goals.html:624` |
| C13 | **"Team"** nav tab | navigation change (excluded by the task constraints) **and** not in the roadmap | `goals.html:233` |

---

## Applied — 2026-12-07 (`feat/ui-goals-restyle`)

Visual-only pass: no route, API-call, permission, focus or Bits UI change; the
only API addition is reading the roadmap-3.17 goal fields.

- **Bucket A (foundations)** — all applied: A1 density token (36 px ≥900px /
  44 px below, `DESIGN.md` updated), A2 `--minerva-shadow-panel` +
  `--minerva-shadow-float`, A3 `--minerva-manual-wash` (+ dark), A4 StatusMark
  11 px / line-height 1, A5 `ui/Avatar` (24 px, list owner cells + detail rows).
- **Bucket B** — all applied: B1 `.table-card` shadow, B2 `td` pad `8 12` + 44 px
  rows, B3 mono count line (text kept **"N goals"** only), B4 mono "computed"
  text, B5 detail grid re-arranged (Milestones main, Description + Details
  aside), B6 handset strip above the grid carrying the manual-status explanation
  + `StatusOverrideControl` (owner decision; also explains the computed state),
  B7 bordered panel head (pad `12 16`, inline count), B8 mobile card pattern
  (14 px inset, 10 px row gap, `--minerva-shadow-panel`), B9 `dt` tracking
  `.1em`, B10 slim thermo beside linked-milestone figures. `StateCard` gained
  `--minerva-shadow-panel` (shared ripple to every state card).
- **Reinstated from bucket C** (now data-supported via the 3.17 goal fields):
  C1 list Progress column (`.fill--slim` + `{done} of {total} - {percent}%`),
  C3 Milestones count column, C2 detail "The fill" headline bar (`.fill--head`
  16 px). C4, C5, C6, C7, C8, C9, C10, C11, C12, C13 stay dropped as written.
- **Intentional deviations from the prototype** (verified in the pass):
  aside column 320 px not 330 and stacked mobile order Details **first** (the
  task brief fixed both); no owner chip in the detail title block; the handset
  strip wears a transparent border when computed so the manual↔computed swap
  cannot shift layout; dark shadows use the dark foreground token (the prototype
  ships no dark shadow variant); `StateCard` keeps the icon circle and 21 px
  title (C7/C10 hold); progress figures join with `" - "`, not `"·"`.
- **Verification**: CDP computed-style comparison vs the prototype at
  1280/480 light+dark (geometry ±1 px, colours within tolerance), page figures
  matched against `GET /api/goals` (zero / partial / all-done goals and a
  two-milestone goal summing both), the link/unlink, override, edit, add,
  delete and read-only flows re-run, no horizontal scroll at 1280/900/480, plus
  milestone and task smoke pages.

---

## Appendix — extraction coverage & shortcuts

Surfaces captured (computed styles): list 1280/480 light+dark, manual-row tint,
detail 1280/480 light+dark, manual detail row, filtered-empty + forced first-load
error, plus all prototype frames (list, detail, states, mobile) at their declared
sizes. Live "dark" reads are element computed colours (custom-property re-reads
are unreliable under `prefers-color-scheme` emulation).

Deliberate shortcuts:
- `detail-480-dark` not re-extracted — colours are viewport-independent; light/dark
  detail colours were read at 1280.
- The **unfiltered zero-goal** empty state was not rendered (the seed DB is
  populated); the filtered `EmptyState`/`StateCard` provided the card metrics used
  in B8/C10.
- Prototype frames are fixed-width `<figure>`s, read once at their authored width.
- The goal-search live box needed the native value setter + `input` event to reach
  the filtered-empty state; the error state used a
  `Page.addScriptToEvaluateOnNewDocument` fetch patch — both are test-harness
  mechanics, not product behaviour.
