# Admin restyle audit — `/admin/people` · `/admin/invitations` · `/admin/sso` + account menu vs `admin.html` prototype

Comparing the live admin area (`apps/web` — the Big Read world, roadmap 2.4/2.5/2.7)
against the proposed redesign `docs/design/prototypes/admin.html`, and both against
`DESIGN.md`. Audit only — nothing here is applied.

**Method.** Headless Chrome over CDP (`bun`, native WebSocket,
`scripts/design-audit/extract.mjs`) read `getComputedStyle` for matching selectors
on the prototype frames and on the live app, at **1280 and 480 px, light and
dark** — header + user chip, the admin sub-nav, table header/rows/cells, badges,
action controls, dialogs, the one-time-link box, the SSO banner, the account menu
and its mobile sheet. Prototype served from a static copy on `:8788`; live app on
the compose stack at `:3000` (admin session via the extractor's `--login`). Specs
and raw outputs: `scripts/design-audit/spec-admin-*.json`,
`out-admin-*.json`.

**Scope guardrails.** No proposals for navigation, permissions or API shape.
Prototype CSS variables are mapped onto the existing `--minerva-*` tokens (no new
palette). Foundations the goals restyle already landed — the
`--minerva-control-h` density token (36 px ≥900px / 44 px below),
`--minerva-shadow-panel` / `--minerva-shadow-float`, `ui/Avatar` (24/30),
`ui/StatusMark` / `HoldMark`, the density-sized `Button` / `Input` / `Select` /
`ConfirmDialog` / `LinkDialog` — are **reused, not re-proposed**.

## How to read

- **Bucket A** — a shared token or shared-component change (fix lives in
  `tokens.css`, `base.css`, `dialogs.css` or a shell / `ui/` component and ripples
  out). Named component + change.
- **Bucket B** — page-level CSS only (`admin/+layout.svelte`,
  `admin/people/+page.svelte`, `admin/invitations/+page.svelte`,
  `admin/sso/+page.svelte`).
- **Bucket C — drop** — the prototype shows something the API does **not**
  support, or something that **conflicts with `DESIGN.md`** (line cited). Do not
  build.
- **Bucket D — new behaviour** — genuinely new interaction/state, not styling.
  Named, costed in one line; none is in the roadmap, so each needs a roadmap item
  before building.

`tokens.css` already implements `DESIGN.md`. The palette deltas below are mostly
"the prototype deviates from the token system" — each is either adopted (A/B) or
dropped (C). The density token from the goals restyle **already matches** the
prototype everywhere it applies: live `Button` / `Select` / `Input` measure
h36 @1280 and h44 @480 on all three admin pages — the proto's core sizes.

## Prototype variables → live tokens

The prototype palette is byte-identical to `tokens.css` (same Big Read values);
nothing needs re-definition.

| prototype var (`admin.html` `:root`) | light value | live token | status |
|---|---|---|---|
| `--ground` | `#e9ece5` | `--minerva-bg` | match |
| `--panel` | `#fbfcf9` | `--minerva-surface` | match |
| `--ink` | `#161a17` | `--minerva-fg` | match |
| `--slate` | `#55605a` | `--minerva-fg-muted` | match |
| `--accent` | `#2f7d5b` | `--minerva-accent` | match (riso green) |
| `--hairline` | `ink 13%` | `--minerva-border` | match |
| `--track` | `ink 9% + panel` (`#e6e8e5`) | (row/ghost wash, hardcoded `color-mix`es) | value exists, no token — same as goals audit A2-era; `--minerva-manual-wash` precedent could host a `--minerva-wash` later, not required |
| `--shadow-panel` | `0 1px 3px ink 6%` | `--minerva-shadow-panel` | match — **token exists** (goals restyle); admin pages simply don't use it (B1) |
| `--shadow-float` | `0 12px 32px ink 14%` | `--minerva-shadow-float` | match — token exists, overlays already point at it |
| `--mono` | Spline Sans Mono stack | `--minerva-font-figures` | match |
| `--disp` | display stack | `--minerva-font-display` | match |
| `--error-text` | `#c0392b` | `--minerva-error-text` | match (proto `mi-danger` `rgb(192,57,43)` = same red) |

Dark side: proto `.dark` frames measure `#12160f` ground / `#1a201a` panel /
paper-15% hairlines / accent `#4fae83` — identical to `tokens.css` dark. No dark
delta anywhere in the admin area.

---

## Bucket A — shared token / component changes

| # | element | prototype | live | change → file |
|---|---|---|---|---|
| A1 | **account menu / sheet shell** (see "Account menu") | menu w **304** pad 6 radius 10 `--shadow-float`; ink identity block (`acct-id`, bg ink, paper text, radius 8, pad `12 14`, avatar 40, name 15/700, **mono** email at paper 72%, role badge paper-18% fill); section labels 10.5/600 uppercase ls 1.05; items 13/600 h36 radius 8 pad `0 10` | Header.svelte `.usermenu` w **240**, plain text head (name 15/600, email 13, role 12, no fill), Separator, ThemeToggle, Sign out; UserSheet id block on plain surface with grey-bordered avatar | Restyle the popover + sheet chrome to the proto: `width: 304px`, ink identity block, section label style, item metrics. **Keep `ui/Avatar` at its 30 px size inside the block** (proto's 40 px is not an Avatar size — DESIGN.md L238 defines 24/30). Files: `shell/Header.svelte`, `shell/UserSheet.svelte`. |
| A2 | **segmented control (Appearance) on-state** | seg track `--track` pad 3 pill; button h32 (h44 in sheet) 12.5/600; **on = panel + `--shadow-panel`** (floating paper pill) | ThemeToggle `.seg` — on-state is a **solid ink block with surface text** | Adopt the proto on-state (panel + shadow) in `shell/ThemeToggle.svelte`. Ripples to every Appearance control (menu + sheet, both schemes). The ink-solid look reads as a pressed button; the floating-pill look matches the sub-nav pattern the proto uses everywhere. |
| A3 | **badge** | h **22** pill, 10.5/600 **uppercase** ls .084em, **no border**, wash fills (on: `#dae8e0`/`#2b6b4f`; off: `--track`/slate; warn ochre) | admin pages hand-roll `.badge`: h **28** r10 **bordered** 12.5/500 sentence-case, transparent bg — three near-copies across people/invitations/sso | New shared `ui/Badge.svelte` (size from the density token; variants `on` / `off` / `warn` / `danger` mapped to existing status tokens, neutral = `--track`). Consumed by all three admin pages. Alternatively keep the current bordered look — but then extract it once instead of three copies. |
| A4 | **banner chrome** | pad `14 16`, panel bg + hairline + **`--shadow-panel`**; title 15/700 display, sub 12.5 slate | `ui/Banner` plain pad `10 10 10 14`, hairline, **no shadow** | Add `--minerva-shadow-panel` + title weight to `ui/Banner.svelte` (matches `.table-card` / form-card after B1 — one card recipe everywhere). Minor. |

## Bucket B — page-level CSS only

| # | element | prototype | live | change → file |
|---|---|---|---|---|
| B1 | **card shadows** | table / addrow / banner all carry `--shadow-panel` | `.table-card` / `section.card` boxShadow **none** | `box-shadow: var(--minerva-shadow-panel)` — token exists. `admin/people/+page.svelte`, `admin/invitations/+page.svelte`, `admin/sso/+page.svelte` |
| B2 | **admin sub-nav** | track pill container (pad 3, r pill); tab h36 pill 13/600; **active = panel + `--shadow-panel`**; mobile: full-width track pill, tabs flex-grow h44 | flat text tabs pad `8 14` 14/500; active = accent 12% wash, no container; mobile wraps plain | Rebuild `.admin-tabs` as the segmented pill (`admin/+layout.svelte`). Pure CSS/markup of the existing links — no Bits Tabs needed (it is navigation, keep `<a>`). |
| B3 | **row density** | `td` pad `6 12` (row ≈48); `th` pad `10 12` | `td` pad `14 16`; `th` `12 16` | `td` pad → `8 12` (the goals-restyle value; proto's `6 12` is tighter than the goals world). `people` + `invitations` tables |
| B4 | **email in mono** | `p-mail` mono 12 slate; mobile `.mail` mono 12; identity email mono | email cells **sans 14.5** slate | `td.email` → `var(--minerva-font-figures)` 12.5. DESIGN.md L190 Tabular Figures Rule (emails/figures read in columns). `people` + `invitations` |
| B5 | **person name weight** | `p-name` 14/700 | `.pname` 14.5/500 | 500 → 600–700 for the primary cell. Minor. `people` |
| B6 | **count line** | `count-line` "5 people · 4 active" 13/500 slate under the header | people page has no count anywhere | Add `N people · M active` from the already-fetched `GET /api/users` array (plain array, no pagination — fully computable client-side). `people/+page.svelte` |
| B7 | **deactivated / dead rows** | `.row-off` **track fill** (light `#e6e8e5`, dark `#333832`) | `tr.deactivated` / `tr.dim` = `opacity .72` | Row wash instead of dimming — opacity fades text below contrast at 13 px. `color-mix(ink 9%, surface)`. `people` + `invitations` |
| B8 | **mobile rows** | designed `.mrow` card: surface, pad `12 14`, hairline, mono mail 12, role 13.5/500, dots 44 | converted `<tr>` (border + radius, pad `7 12`, `::before` labels, row hairline dropped) | Restyle the <900 stacked card to the proto pattern (pad `12 14`, keep labels). `people` + `invitations` |
| B9 | **header hairline** | `.hdr` border-bottom hairline (both schemes) | header has **no border** | `border-bottom: 1px solid var(--minerva-border)` on the shell header. `shell/Header.svelte` (tiny; matches every proto frame) |
| B10 | **inline addrow** | one-row card: pad `14 16` panel hairline `--shadow-panel`, input h36 14/500 + button inline, no h2, no labels-above | separate `section.card` pad 20 with `<h2>` 17/700 + `Field` labels above inputs | Flatten the invitation / SSO create forms into the addrow row (keep `Field` for a11y, visually inline). Styling only. `invitations` + `sso` |
| B11 | **one-time link box** | `code` mono 12.5, track bg r8 pad `9 12`, hairline | `LinkDialog` — verify against dialogs.css when applied | Point the link code block at the track wash + mono. `dialogs.css` / `ui/LinkDialog.svelte`. Styling delta only — the show-once behavior is untouched |
| B12 | **SSO help disclosure** | `summary` minh 48 pad `12 16` 14/600, borderless | Bits Collapsible trigger 14.5/500, no min height | minh 44–48 + 600 weight on the trigger. `sso/+page.svelte`. Minor |

## Bucket C — drop

| # | prototype element | why drop | evidence |
|---|---|---|---|
| C1 | **visible ink table headers** (`th` bg ink, paper text, 10.5/600 uppercase) | DESIGN.md L198: "Tables are semantic with **visually hidden headers**"; live ships `thead class="vh"` deliberately (screen-reader accessible, `display` stays `table-cell`) | `DESIGN.md:198`; `admin.html` `table.admin th` |
| C2 | **page titles 36 px / mobile 26 px** | DESIGN.md L263: PageHeader 27 px, 21 px mobile — live measures exactly 27/21 via the shared `PageHeader` | `DESIGN.md:263`; proto `m-page-title` 26 px |
| C3 | **SSO "Matches — N people" column** | `SsoGroupRuleResponse` carries only `{id, group_name, role}` — no membership count exists; the IdP is the only source of group membership and it is consulted at sign-in, never listed | `.claude/skills/minerva-api/references/sso.md`; `server/interface/src` `SsoGroupRuleResponse` |
| C4 | **invitation "Copy link" row action** | the raw invite token is shown **exactly once at creation** and is not recoverable — a per-row copy action would need the token back | `.claude/skills/minerva-api/references/invites.md` ("cannot be recovered afterwards"); live already re-issues instead |
| C5 | **banner dot + "Rules active" / "No rules" dot badge** | Round-Dot Rule (DESIGN.md L173, L246): status dots mean On Track / At Risk / Off Track — a rules on/off indicator borrows the status vocabulary for a config flag | `DESIGN.md:173,246`; proto SSO banner 10px ink/slate dots |
| C6 | **user chip restyle** (h40 track-bg pill, name 14/500, **role dropped**, radius 10) | DESIGN.md L241 defines the chip exactly as live: Avatar 30 + name 13/500 + role small-caps → Popover; <900 a 44 px avatar button → bottom sheet. Live matches the spec; the proto drifts | `DESIGN.md:241`; live `Header.svelte` measures 38/transparent/13/500 + role caps |
| C7 | **row action buttons 14/700** (`.act`, `.btn` micro-bold) | DESIGN.md L275: primary button label 18 px+; live density-sized buttons carry 18/500 primary, 14.5/500 secondary | `DESIGN.md:275` (same call as goals audit C8) |
| C8 | **mobile bottom `.tabbar`** (h64, 5 tabs) | navigation change — explicitly out of audit scope, and no bottom-nav exists in the shell or roadmap | proto band 3; excluded by the task guardrails |
| C9 | **identity-block avatar 40 px** | Avatar's defined sizes are 24/30 (DESIGN.md L241 chip 30); inventing a 40 size for one menu is a new token for one use | `DESIGN.md:238-241`; fold into A1 at 30 px |

## Bucket D — new behaviour (needs a roadmap item first)

| # | behaviour | proto location | what it costs |
|---|---|---|---|
| D1 | **"Density" segmented control** ("Comfortable / Compact", "New" badge) in the account menu + sheet — a user-persisted UI density preference | band 2 figs 1–2, band 4 | Live density is one responsive token (`--minerva-control-h`, 36/44 by viewport) with **no user override**. Needs: a persisted pref (localStorage, `minerva-theme` precedent), a second control-height scale, and a re-flow audit of every control. Real work; nothing in the roadmap |
| D2 | **"Reset my dashboard layout"** menu item | band 2 (`acct-mi` "Reset my dashboard layout"), band 4 sheet | No persisted layout state exists anywhere (nothing to reset). Blocked until some feature stores per-user layout; then this item is trivial |
| D3 | **per-row `⋮` actions menus** replacing inline controls (People: Reset password / Deactivate / danger items; Invitations: Re-issue / Revoke) — w190 menu, items h36, danger 13/600 in error red | band 1 figs 2–3, band 3 mobile | New interaction layer: Bits DropdownMenu per row, keyboard story, and the existing ConfirmDialog flows hang off menu items. Styling of the menu itself is A-grade (`--shadow-float`, radius 10); the **replacement of inline controls** is the decision. Current inline layout is one click shorter |
| D4 | **role change via dialog with embedded picker** (proto confirm dialog carries a role `<select>` + explanation + "Applies the next time … opens Minerva") | band 1 fig 5 | Live is inline Select + Apply, then a message-only `ConfirmDialog`. Moving the picker into the dialog changes the flow (two-step, draft state inside the dialog) and needs a dialog-capable host beyond `ConfirmDialog`. Data is fully supported (`PUT /api/users/{id}/role`); it is a flow decision |

## Account menu — the required comparison

`admin.html` is the prototype that contains the account menu (band 2 "Account
menu · desktop" figs 1–4, band 4 "Account menu · mobile" figs 1–2). Its exact
content, top to bottom:

1. **Identity block** (ink fill in light, paper fill in dark): avatar 40,
   name 15/700, **mono email** (paper 72%), role badge (`"Staff"`, paper-18% fill).
2. Section **"Appearance"** — segmented radiogroup **System / Light / Dark**.
3. Section **"Density"** with a **"New"** badge — segmented radiogroup
   **Comfortable / Compact**.
4. Separator (`hr.mi-sep`).
5. Menu item **"Reset my dashboard layout"**.
6. Menu item **"Sign out"**.

Live (measured + read):

- `shell/Header.svelte` — chip (Avatar 30 + name 13/500 + role small-caps;
  **matches DESIGN.md L241**, so the chip itself is C6) opens a Bits Popover
  240 px: plain name/email/role head, Separator, `<ThemeToggle/>`, Sign out.
- `shell/UserSheet.svelte` (Bits Dialog bottom sheet, <900) — close button
  (34 px — below the 44 touch minimum, worth bumping when the sheet is restyled),
  id block on plain surface, **an "Admin" entry for admins the prototype sheet
  lacks** (keep it — the proto has no admin entry in the sheet, the live one is
  the only mobile admin affordance), ThemeToggle, Sign out, sign-out error alert.
- **Appearance already exists live** (`ThemeToggle`, persists `minerva-theme`)
  — do **not** re-propose it; its on-state styling is A2.
- **Density** and **Reset my dashboard layout** do not exist → D1 / D2.

**DESIGN.md observation (not a delta):** L203 (Poster-Stock Chrome Rule)
documents an Appearance segmented control that **persists** `minerva-theme`,
while L290 says "Don't build a manual dark-mode toggle or **persist a theme
choice** — OS scheme only." The live app and this prototype both follow L203.
The two lines contradict each other; the owner should reconcile DESIGN.md
(one-line edit either way) before the account-menu pass, so the pass doesn't
entrench whichever line is the mistake.

---

## Appendix — extraction coverage & shortcuts

- Tooling: `scripts/design-audit/extract.mjs` (drives the already-running Chrome
  on `:9244` over CDP; never launches/kills anything; `--login` signs in as the
  bootstrap admin and clears `minerva-theme` first). Specs:
  `spec-admin-proto.json` (66 selectors), `spec-admin-proto-dark.json` (19),
  `spec-admin-live.json` (40, run against all three pages). 15 output files,
  `out-admin-proto-*` + `out-admin-{people,invitations,sso}-live-*`.
- The extractor measures the **first match** per selector; `MISSING:…` values are
  recorded below, never guessed.
- **Prototype frames are `<figure>` elements** addressed as
  `body > div:nth-of-type(B) > div:nth-of-type(2) > figure:nth-of-type(K)`;
  proto dark was measured via the poster's own `.dark`-class frames, not scheme
  emulation. The "480" proto run reports `__viewport [1308, 2180]` — the poster
  page does not reflow; all mobile proto values come from the explicitly drawn
  480-px-wide frames (`.mrows`, `.tabbar`, `.sheet`), which are the intended
  mobile spec.
- **Live dark** used CDP `prefers-color-scheme: dark` emulation (the app's OS
  path, with stored theme cleared) — matches what a dark-OS user sees.
- **Click-only live states were read from source, not measured**: opened user
  menu, opened account sheet, ConfirmDialog / LinkDialog contents, tooltips,
  row-edit rows. The proto equivalents were measured (they are static frames).
- **Dev-DB data gaps**: no deactivated users (`tr.deactivated`,
  `.badge.deactivated` MISSING), no SSO rules (SSO page renders the rules-off
  banner; the rules table, its `th`/`td` and the banner--on state are MISSING),
  invitations contain only accepted/pending rows (`.badge.dead`/expired MISSING,
  `td` count 10). B7's live opacity values are from source.
- `admin-tab.count: 4` / `admin-tab-active.count: 2` on live: the selector
  `nav[aria-label]` also matched the **main** nav's `.tab` elements — live
  sub-nav values (pad `8 14`, 14/500, accent-wash active) are from
  `admin/+layout.svelte` source, not these aggregates.
- `th.display: "table-cell"` on live despite `thead class="vh"`: the `vh` class
  hides via clip/absolute-position, not `display:none` — intentional, keeps
  headers in the a11y tree (relevant to C1).
- Proto `.btn-primary` is MISSING in the People-default frame (no primary
  button there); the primary "Invite" / "Add rule" buttons were instead measured
  on the live pages (h36, 18/500, accent) and the proto `.btn` class read from
  source (h36, 14/700 → C7).
- The prototype's People frame shows a "you" row + tooltip ("This is your
  account — …") which the live page already implements with a Bits Tooltip on
  the disabled controls — behaviour match; tooltip chrome was not measurable
  without hover (appendix, not a bucket).
