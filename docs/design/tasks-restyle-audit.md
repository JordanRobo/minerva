# Tasks restyle audit — `/tasks` vs `tasks.html` prototype

**AUDIT ONLY — nothing applied.** Comparing the live **roadmap 4.1/4.2/4.6**
task board (`apps/web` — the Big Read world) against the proposed redesign
`docs/design/prototypes/tasks.html`, and both against `DESIGN.md`.

**Method.** Headless Chrome over CDP (`bun`, native WebSocket) read
`getComputedStyle` for matching selectors on the prototype frames and on the
live app, at **1280 and 480 px, light and dark** — page title, board columns,
column heads and the dot ramp, cards (backgrounds / radii / paddings), card
meta rows, the Blocked badge, the move control, the drag states, the toast, the
blocked-confirm dialog, the add-task drawer, and the mobile tab strip / bottom
sheet. Prototype served from a static copy on `:8788`; live app on the compose
stack at `:3000` (`--login`, seed board tasks in all four columns). Specs:
`scripts/design-audit/spec-tasks-proto.json` / `spec-tasks-live.json`.

**Scope guardrails.** No proposals for navigation, permissions or Bits UI
swaps. Prototype CSS variables are mapped onto the existing `--minerva-*`
tokens (no new palette). The 36 px desktop / 44 px mobile density is already
the live `--minerva-control-h` token and verified in the extraction — it is
**not** re-proposed here.

## How to read

- **Bucket A** — a shared token or shared-component change (the fix lives in
  `tokens.css` / `base.css` / a `ui/` component and ripples out).
- **Bucket B** — page-level CSS only (`tasks/+page.svelte`,
  `board/BoardColumn.svelte`).
- **Bucket C — drop** — the prototype shows something the API / roadmap do
  **not** support, or something that **conflicts with `DESIGN.md`** (line
  cited). Do not build.
- **Bucket D — new behaviour** — a feature, not a style. Backend / roadmap
  work named per row; a restyle pass must not silently grow the product.

The board is the **most already-converted** surface audited so far: the live
page already ships the round dot ramp (`base.css` `.sq`), the ground-tinted
cards, the hover contract, the grab cursor, the 700 ms landing wash, the
one-shot **Undo row** and the blocked-move confirm — all per `DESIGN.md` L248 /
L260. The brief's expectation of a missing Undo row does **not** hold on this
branch: `tasks/+page.svelte` L76 + L343–348 implement it as the DESIGN'd notice
row. What remains below is accordingly small.

## Prototype variables → live tokens

The prototype palette is byte-identical to `tokens.css`; nothing needs
re-definition.

| prototype var (tasks.html `:root`) | light value | live token | status |
|---|---|---|---|
| `--ground` | `#e9ece5` | `--minerva-bg` | match |
| `--panel` | `#fbfcf9` | `--minerva-surface` | match |
| `--ink` | `#161a17` | `--minerva-fg` | match |
| `--slate` | `#55605a` | `--minerva-fg-muted` | match |
| `--accent` | `#2f7d5b` | `--minerva-accent` | match (riso green) |
| `--accent-hover` | green 82% + ink | Button hover (hardcoded) | match |
| `--hairline` | ink 13% / transparent | `--minerva-border` | match |
| `--track` | ink 9% + panel | card bg / ghost hover (hardcoded; live card = `--minerva-bg` ground tint) | same intent, different mix — no new token (see B-notes) |
| `--at-risk` / `--off-track` | `#c1841a` / `#c0392b` | `--minerva-status-*` | match, **unused by this prototype** (the board correctly spends no health hues — D12 puts overrides on goals/milestones, not tasks) |
| `--error-text` | `#c0392b` | `--minerva-error-text` | match |
| `--shadow-panel` / `--shadow-float` | `0 1px 3px 6%` / `0 12px 32px 14%` | `--minerva-shadow-panel` / `--minerva-shadow-float` | match (tokens exist; extraction confirms live columns/cards already use them) |
| `--mono` | mono stack | `--minerva-font-figures` | match |
| `--disp` | display stack | `--minerva-font-display` | match |

Note: the tasks prototype carries **no `--pen`** — correct; nothing on a task
is hand-set, so pen-blue appears nowhere (DESIGN L129 reserves it).

---

## Bucket A — shared token / component changes

| # | element | prototype | live | change → file |
|---|---|---|---|---|
| A1 | **Avatar deactivated variant** | dashed 1px slate ring, transparent bg, slate initials (`.avatar.off`, tasks.html L113) | `ui/Avatar.svelte` renders identically for deactivated people ("Deactivated styling is undecided", component comment); the board only appends "(deactivated)" text | Add a `deactivated` variant to `ui/Avatar.svelte` (dashed slate ring on transparent, initials slate) — one home, used by the board card, the detail assignee row and every person surface. ⚠ `DESIGN.md` L237–238 defines the Avatar as a solid accent circle only; the variant needs an owner call + a `DESIGN.md` line. |
| A2 | **Neutral chip (Blocked badge)** | pill chip — h22, pad `0 10`, radius pill, bg ink 11% + panel, ink text 10.5/600 ls .08em uppercase (`.badge`) | flat icon+text, slate 12.5px, no chip — copy-pasted inline in `BoardColumn.svelte` `.badge`, `tasks/[id]/+page.svelte` `.badge` and `tasks/RelationPanel.svelte` | Promote a `.chip` utility (neutral pill, ink-on-ink-wash, small-caps) to `apps/web/src/lib/styles/base.css`; point the three badge sites at it. Neutral ink chip = no status hue, so Round-Dot / Hand-Set rules are untouched; the fully-round chip is DESIGN L218 geometry. Application stays per-site (B-sized). |

## Bucket B — page-level CSS only

| # | element | prototype | live | change → file |
|---|---|---|---|---|
| B1 | column head | pad `12 14`; label **ink** 12/700 ls .08 | pad `10 12`; label slate 12/700 ls .08 | pad → `12 14`, label colour → ink (parity with the StatusMark ink label, DESIGN L246). `BoardColumn.svelte` `.col-head` |
| B2 | column total | mono 13/600 slate | mono 12/700 slate | 13/600. `BoardColumn.svelte` `.col-head .fig` |
| B3 | card metrics | pad `12 12 10`, row gap 8 | pad `10 12`, gap 4 | pad `12 12 10`, gap 8 (airier card, one step). `BoardColumn.svelte` `.card` |
| B4 | card person row | separate bottom row: 24 px avatar + name **ink 12.5/500** | assignee is plain slate 13 text inside the shared meta row; no avatar | add the avatar row using existing `ui/Avatar` size 24; name ink. `BoardColumn.svelte` (Avatar.svelte unchanged — pure consumer) |
| B5 | drag feedback | dragged card: panel bg + 2px **accent** outline + `--shadow-float`; 4 px accent insertion pill at the drop point (`.drop-slot`) | dragged card border goes to full ink (`transformDraggedElement`); drop target = 4% fg zone tint (`.drop-hint`); the placeholder li (`.drag-gap`) is invisible | restyle in `BoardColumn.svelte` — the library hooks already exist (`transformDraggedElement`, `dropTargetStyle`, and `.drag-gap::after` as the 4 px pill). No library or behaviour change. |
| B6 | column gap | 12 px | 16 px (`--minerva-space-4`) | 12 px (denser four-up at 1280: measured columns 276 → 280 px). `tasks/+page.svelte` `.board` |

Card background: prototype `--track` (ink 9% over panel, light `rgb(230,232,229)` / dark `rgb(51,56,50)`) vs live `--minerva-bg` ground (`rgb(233,236,229)` / `rgb(18,22,15)`). Both satisfy DESIGN L260 "cards on the ground tint inside the panel"; **keep the live ground tint** — it is a token, the prototype's is a raw mix, and the difference is ~3 points of lightness.

## Bucket C — drop

Unsupported by the API / roadmap, or a conflict with `DESIGN.md`. Evidence cited.

| # | prototype element | why drop | evidence |
|---|---|---|---|
| C1 | **"Blocked · by <task title>"** line on the card | `TaskResponse` carries only the `is_blocked` boolean — **no reference to which task(s) block it**; a task may have several blockers and there is no "primary blocker" concept. `GET /api/tasks/{id}/relations` exists but is per-task (N+1 per board page) | `tasks.md` L38 (`is_blocked` — boolean); `task-relations.md` (per-task endpoint) |
| C2 | count line "17 tasks · 4 columns · 2 blocked" | no aggregate endpoint; the board fetches per-column pages (limit 50) and a client sum of loaded `is_blocked` would silently lie while "Show more" pages remain; "4 columns" is a constant | `tasks/+page.svelte` L34 `PAGE_SIZE = 50`; same argument as goals C4 |
| C3 | page title 32 px desktop / 24 px mobile | `DESIGN.md` Headline = 27 px desktop / 21 px mobile — live measured 27 / 21 ✓ | `DESIGN.md` L184, L263 |
| C4 | toolbar primary label 14/700 | `DESIGN.md`: primary action is a solid block with a paper label at **18 px+** — live is 18/500 ✓ | `DESIGN.md` L227, L275 |
| C5 | dark **toast with Undo** (ink bg, ground text, `--shadow-float`, fixed bottom-left) | DESIGN prescribes the move's answer as a one-shot **Undo row in the notice slot — surface, hairline, one ghost action**, and the live page already implements exactly that (surface bg, 1px hairline, ghost Undo, notice slot above the board). The toast also invents an inverted-ink chrome piece that the Poster-Stock Chrome rule retires | `DESIGN.md` L260, L131, L203; live `tasks/+page.svelte` L343–348 (`.undo-row`) |
| C6 | blocked-confirm wording "waiting on **Book presenter**, which is still in To do … marks the block as **ignored for this term**" | the blocker's title is the C1 missing data, and no ignore-blocks / term concept exists anywhere in schema or roadmap. Live wording ("waiting on tasks that aren't done yet") is honest about what the API knows | `task-move.ts` `blockedMoveConfirm`; `tasks.md` L38 |
| C7 | hollow Backlog dot with a **2px slate** ring | DESIGN L248 defines the one documented hollow exception as a **1px ink-line ring** (Hairline-Only Rule); live `.sq[data-tone='backlog']` is already exactly that | `DESIGN.md` L248, L221; `base.css` L49–53 |
| C8 | active mobile column tab as a raised chip (panel bg + hairline + `--shadow-panel`, no underline) | DESIGN L260: below 900 the tab strip wears the round dots and the **active tab's hand-marker underline**; live does exactly that (`.tab.hand-underline`, green `--hu-color`) | `DESIGN.md` L260; live `tasks/+page.svelte` L556–566 |
| C9 | card **Move** text button (h32, "Move ⌄") | icon-only squares keep the **44 px** square at every width (density token exemption, DESIGN L200); L260 names the control "the ⋮ control … dots mean menu". Live's 44 px icon-only ⋮ with a Bits DropdownMenu is the specified control; the 32 px text button shrinks the touch target and doubles the meaning | `DESIGN.md` L200, L226, L260; live `BoardColumn.svelte` `.move-btn` (measured 44×44) |
| C10 | Add-task **Due date \*** (required marker) | the API validates only the title (plus relation ids); due date is optional everywhere. The live panel sends null and is correct | `tasks.md` L88 (POST 400 conditions: title/milestone_id/assignee_id only) |
| C11 | nav tab **"Team"** (desktop) / **"More"** (mobile bar) | navigation change (excluded by the guardrails) and not in the roadmap — same ruling as goals C13 | `tasks.html` L16/L1633 nav markup |
| C12 | milestone tag uppercased as a micro-label (10.5/600 tracked caps) | DESIGN: milestone tags are **word content and stay in the slate sans** — the live card tag (13 slate + flag glyph, truncating) is the specified treatment | `DESIGN.md` L190, L260 |
| C13 | add-task drawer width 400 px | the shared `SidePanel` (`min(440px, 100vw)`, `dialogs.css` L40) already serves Add task / Add goal / Add milestone identically; 40 px of prototype preference must not resize the shared chrome | `dialogs.css` L35–53 |

## Bucket D — new behaviour (not styling)

| # | prototype element | what it would take |
|---|---|---|
| D1 | toolbar filters — **Milestone** and **Assignee** pickers + **Clear** above the board | Data-supported server-side: `GET /api/tasks` already takes `milestone_id` and `assignee_id` (`tasks.md` L21/L25). But it is new product behaviour: per-column filtered fetches (the four column requests gain the params), filter state shared across columns, "Show more" and the silent refresh must carry the filters, empty-filtered states per column, and the people list fetch. Roadmap item — not a restyle. |
| D2 | mobile Add-task as a **bottom sheet** (grab handle, top corners 10 px, content flows into the sheet) | The live SidePanel is full-width-but-still-a-right-drawer below 900 (`dialogs.css` L49–53). A bottom-sheet presentation is a shared-chrome behaviour change touching all three Add panels and UserSheet's pattern; needs an owner decision, then one variant in `dialogs.css` + Bits Dialog positioning. Not styling-only. |

**Not D (already live, verified in source):** the optimistic PATCH with exact
rollback, the blocked-move confirm, drag via svelte-dnd-action (≥900, edit
roles), the grab cursor, the 700 ms landing wash with shortest-path scroll, and
the one-shot Undo row (re-runs the move path, is itself undoable once —
`tasks/+page.svelte` L74–76, L192–261, `BoardColumn.svelte` L286–309).

## Account menu verdict

**This prototype does NOT contain an account menu.** All frames show only a
static user chip (30 px accent avatar + name, no role, no disclosure, no
dropdown; no Appearance / Density / Reset layout / Sign out frames anywhere).
The live shell already exceeds it: Bits Popover user menu on desktop, bottom
sheet on mobile, Appearance (System/Light/Dark) pin per `DESIGN.md` L203/L241–243.
Nothing for this audit to take or refuse.

---

## Appendix — extraction coverage & shortcuts

- **Surfaces captured (computed styles):** prototype single sheet read at
  1280×800 — every frame measures at its authored width (1280 frames, 480
  `.frame-m` frames); light selectors hit the first (light, desktop) frames,
  `.dark ` prefixes the dark-variant frames, `.frame-m ` the mobile ones
  (`spec-tasks-proto.json`, 38 labels incl. 5 dark). Live `/tasks` at
  1280×800 and 480×800, light and dark (`--scheme`, theme pin cleared via the
  login path), waiting on `.card` (`spec-tasks-live.json`, 28 labels).
- **No task-detail frames.** The prototype ships board-only frames — there is
  nothing to compare against `tasks/[id]/+page.svelte`,
  `tasks/CommentPanel.svelte` or `tasks/RelationPanel.svelte`; they are read
  and produce **zero proposals** in this audit.
- **proto-dark coverage:** dark variants exist for the board (1280), the
  Undo-toast and one 480 board. The add-task drawer, blocked-confirm dialog,
  bottom sheet and the 480 add-task sheet ship **light only** → proto-dark
  values for those are the light values; live dark was measured directly.
- **Seed gaps:** the seeded board tasks carry **no target dates** (live `.due`
  read MISSING at every viewport) and metadata is sparse (4 milestone tags, 1
  assignee, 1 blocked card). The due-date and assignee rows were therefore
  compared from the two sources' CSS (proto mono 12/500 slate vs live fig
  12.5 slate — already equivalent) rather than measured pairs. The AUDIT
  detail task (assignee + comment + blocked) confirms the detail page renders
  but has no prototype counterpart to diff.
- **Transient states:** `.undo-row` (live) renders only after a move; its
  values are quoted from `tasks/+page.svelte` L461–474 (surface, hairline,
  radius token, pad `8 12`). The prototype `.dragging` card and `.drop-slot`
  were measured from the single "Card dragging" frame (counts of 1 — expected).
- **Prototype artifact:** `.avatar.off` measures 14 px wide inside the flex
  meta row (the prototype's own collapse bug); the intended 24 px dashed ring
  is quoted from its CSS L112–113. The `.coltab` light pass measured the
  first tab, which is the active one — inactive-tab values come from the CSS
  (slate 13/600, transparent).
- Live "dark" reads are element computed colours under emulated
  `prefers-color-scheme` (custom-property re-reads remain unreliable).
- Deliberate non-extractions: the add-task panel on live (requires a click
  sequence — field parity was established from `AddTaskPanel.svelte` source
  instead: identical six fields, same order, same optional/required rules),
  and the move dropdown contents (source: `Move to <label>` items vs the
  prototype's identical menu — match).
