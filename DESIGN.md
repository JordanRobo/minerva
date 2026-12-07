---
name: Minerva
description: "The Big Read — a school reading-race thermometer set like a risograph fundraiser poster: sage paper, one green that is brand and progress, round status dots, pen-blue hand marks, tabular mono figures."
colors:
  ground: "#e9ece5"
  panel: "#fbfcf9"
  ink: "#161a17"
  slate: "#55605a"
  ink-line: "#161a1722"
  accent: "#2f7d5b"
  accent-hover: "#276b4e"
  brand-tick: "#2f7d5b"
  status-on-track: "#2f7d5b"
  status-at-risk: "#c1841a"
  status-off-track: "#c0392b"
  status-complete: "#161a17"
  manual-pen: "#2c5aa0"
  error-text: "#c0392b"
  ground-dark: "#12160f"
  panel-dark: "#1a201a"
  ink-line-dark: "#e9ece526"
  accent-dark: "#4fae83"
  brand-tick-dark: "#5fc192"
  status-at-risk-dark: "#e0a83c"
  status-off-track-dark: "#e0654f"
  manual-pen-dark: "#7ea6e8"
typography:
  display:
    fontFamily: "'Bricolage Grotesque', system-ui, -apple-system, 'Segoe UI', sans-serif"
    fontWeight: 700
    letterSpacing: "-0.015em"
  body:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', sans-serif"
    fontSize: "16px"
    lineHeight: 1.6
    fontWeight: 400
  figures:
    fontFamily: "'Spline Sans Mono', ui-monospace, SFMono-Regular, Menlo, monospace"
    fontFeature: "tnum"
    fontWeight: 400
  label:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', sans-serif"
    fontSize: "11px"
    fontWeight: 600
    letterSpacing: "0.1em"
rounded:
  panel: "10px"
  item: "8px"
  pill: "999px"
  circle: "50%"
spacing:
  "1": "4px"
  "2": "8px"
  "3": "12px"
  "4": "16px"
  "5": "20px"
  "6": "24px"
  "7": "32px"
  "8": "48px"
components:
  button-primary:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.panel}"
    rounded: "{rounded.panel}"
    padding: "0 20px"
    height: "44px (36px at ≥900px)"
  button-primary-hover:
    backgroundColor: "color-mix(in oklch, #2f7d5b 88%, black)"
  button-secondary:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    rounded: "{rounded.panel}"
    padding: "0 16px"
    height: "44px (36px at ≥900px)"
  button-ghost:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    rounded: "{rounded.panel}"
    padding: "0 10px"
    height: "44px (36px at ≥900px)"
  text-input:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.ink}"
    rounded: "{rounded.panel}"
    padding: "0 14px"
    height: "44px (36px at ≥900px)"
  nav-tab:
    backgroundColor: "transparent"
    textColor: "{colors.slate}"
    activeTextColor: "{colors.ink}"
    activeUnderline: "hand-drawn marker stroke in {colors.brand-tick}"
  status-dot-on-track:
    backgroundColor: "{colors.status-on-track}"
    rounded: "{rounded.pill}"
    size: "10px"
  status-dot-at-risk:
    backgroundColor: "{colors.status-at-risk}"
    rounded: "{rounded.pill}"
    size: "10px"
  status-dot-off-track:
    backgroundColor: "{colors.status-off-track}"
    rounded: "{rounded.pill}"
    size: "10px"
  status-dot-complete:
    backgroundColor: "{colors.status-complete}"
    rounded: "{rounded.pill}"
    size: "10px"
  thermometer-fill:
    backgroundColor: "{colors.status-on-track}"
    rounded: "{rounded.pill}"
    height: "12px"
  thermometer-fill-slim:
    backgroundColor: "{colors.status-on-track}"
    rounded: "{rounded.pill}"
    height: "7px"
  hand-mark:
    backgroundColor: "{colors.manual-pen}"
    size: "20px"
---

# Design System: Minerva

## Overview

**Creative North Star: "The Big Read"**

Minerva's interface is a reading-race thermometer by the office door, printed like a risograph fundraiser poster. The term's progress is one fill the whole staff watches climb — not a KPI dashboard, not a stat-card row. Sage-tinted paper (#E9ECE5) carries near-white panels (#FBFCF9) under green-black ink (#161A17); one green (#2F7D5B — the wordmark's own tick) is simultaneously the brand and the progress; at-risk ochre and off-track riso red flag trouble; Complete settles into ink itself. Wherever a real percentage exists it renders as a rounded fill bar, and status reads as a filled round dot beside an ink label — legible from across the room.

The world is riso print, so its rejections follow from the medium: no gradients, no glass, no gloss, no hard offset shadows — ink sits flat on paper, one colour per pass. And one hue is reserved absolutely: pen-blue (#2C5AA0) is the hand-set mark, the colour a person signs a chart with. It appears nowhere else in the system, and it is never a status hue.

The chrome sits on the poster's own stock: the header bar and nav row are paper, not ink — the old ink rail is retired. The one hand-made mark on the chrome is the active tab's green marker underline, drawn as a wobbly masked stroke, not a hard rule.

**Key Characteristics:**
- Sage paper ground, near-white panels, green-black ink; flat riso colour, no effects
- One green carries brand and progress — the wordmark tick, the primary block, the On Track dot, the healthy fill
- Status renders as a filled 10px round dot beside an ink small-caps label — never coloured text
- Progress is a rounded fill bar (the thermometer) driven by real counts, tinted by effective status
- A hand-set status is marked in pen-blue — a hand-drawn stroke plus a faint row wash; the hue exists nowhere else
- Bricolage Grotesque display headings, system sans body, Spline Sans Mono tabular figures on every count, date and stamp
- Fully-round dots, chips and fills; 10px panel radii; every rule a 1px hairline

## Colors

Sage paper under green-black ink with exactly four signal hues, one reserved pen hue, and one green doing double duty as brand and progress.

### Primary
- **Riso Green** (#2F7D5B; dark mode #4FAE83, hover #276B4E / #5CBF92): the primary action is a solid green block with a paper label; the wordmark's tick; the On Track dot; the healthy thermometer fill. Brand and progress are literally one token (`--minerva-accent` and `--minerva-brand-tick` share the value on light; the dark tick lifts further, to #5FC192). The label on the block is panel surface — white on green in light mode, near-black on green in dark mode. This same green is the active-tab marker underline and the avatar's solid block.
- **Focus and selection stay green**: the focus ring is a 2px Riso Green outline; text selection is a 26% green wash. No fourth accent exists.

### Secondary (the board's signal colours)
- **On Track** (= Riso Green #2F7D5B; dark #4FAE83): the healthy dot and default fill.
- **At Risk Ochre** (#C1841A; dark #E0A83C): muted riso ochre, not a bright amber — a poster's second pass.
- **Off Track Riso Red** (#C0392B; dark #E0654F): status square-turned-dot and fill tint; also the hue of semantic error copy (see below).
- **Complete** (= ink #161A17; paper #E9ECE5 in dark mode): settled reads neutral-final; the world spends no colour on finished work.

### Tertiary
- **Pen Blue** (#2C5AA0; dark #7EA6E8): the hand-set mark exclusively — the HoldMark stroke, the manually-set row wash, the "N by hand" note. It means exactly one thing: a person set this by hand. It is never a status hue, never an accent, never decoration.

### Neutral
- **Paper Ground** (#E9ECE5): page canvas — sage-tinted, warm-neutral riso stock. Dark mode: deep green-slate #12160F.
- **Panel** (#FBFCF9): boards, cards, tables and the header bar — the poster's highlight white. Dark mode: #1A201A.
- **Ink** (#161A17): body text, headings, rules, the Complete dot. In dark mode the foreground is chalk #E9ECE5.
- **Slate** (#55605A): secondary text, small-caps heads and metadata. Dark mode: #9FA9A0.
- **Ink line** (ink at ~13% on paper, `#161A1722`; paper at ~15% on dark, `#E9ECE526`): every rule and divider — all of them 1px.

**Error copy.** Semantic error text is the Off Track hue — pure #C0392B in light mode, lifted toward foreground in dark mode (`color-mix(in oklch, … 65%, fg)`) so small text clears 4.5:1 on the dark ground. Status dots and fills keep the pure hue in both modes.

### Named Rules
**The One Green Rule.** Brand and progress are the same green. The tick colour appears on the wordmark, the primary block, the On Track dot and the healthy fill — and nowhere as a third meaning. The wordmark's artwork is never recoloured, and the tick never appears beside status dots as if it were one.

**The Hand-Set Rule.** Pen-blue means exactly one thing: a person set this by hand. It renders as the hand-drawn HoldMark stroke over a faint pen-blue wash on the row (10–13% over the panel), with the computed status still shown alongside in mono ("computed On Track"). The hue appears in no other context — never as accent, warning, link or decoration.

**The Round-Dot Rule.** Status is a filled 10px round dot beside an ink small-caps label — never coloured text, never a sharp square. The dot carries the hue; the words stay ink (or slate); the dot is `aria-hidden` and the words carry the meaning.

## Typography

**Display Font:** Bricolage Grotesque (self-hosted variable file, weights 200–800; fallbacks `system-ui, -apple-system, "Segoe UI", sans-serif`)
**Body Font:** system sans (`system-ui, -apple-system, "Segoe UI", sans-serif`) — one workhorse face for all words
**Label/Mono Font:** Spline Sans Mono (self-hosted via @fontsource; fallbacks `ui-monospace, SFMono-Regular, Menlo, monospace`), tabular figures, weights 400/500/600 only

**Character:** Bricolage Grotesque is the poster voice — warm, slightly quirky, set tight and heavy on every heading and poster title; the system sans does the plain work of prose; the mono is not a costume but the ledger face — counts, dates and stamps that must line up. Newsreader appears exactly once: as official brand artwork (the wordmark SVG), never loaded as an interface font.

### Hierarchy
- **Headline** (Bricolage Grotesque 700, 27px desktop / 21px mobile, line-height 1.15, -0.01em): page titles via the shared PageHeader; all headings h1–h6 are Bricolage 700 with -0.015em tracking and balanced wrap (base layer).
- **Poster figure** (Spline Sans Mono 500, 22px, line-height 1, tabular): the thermometer totals on the dashboard. Headline bar titles take Bricolage 700 17px.
- **Body** (400, 16px, line-height 1.6): prose, descriptions, row titles (row titles at 14.5px/500).
- **Label** (600, 10.5–12px, uppercase, tracked 0.08–0.14em, slate): column heads, kind tags, legend items, the board foot stamp.

### Named Rules
**The Tabular Figures Rule.** Every count, date and stamp is Spline Sans Mono with tabular figures (the `.fig` utility) — never proportional numerals in a sans face, and never mono used to dress up prose. Milestone tags and other word-content stay in the slate sans.

**The Wordmark-Only Newsreader Rule.** Newsreader is official artwork, not an interface font: the brand wordmark ships as path-based SVG so it cannot drift, and the typeface itself is not loaded in the app. Font-detector warnings about overused serifs are false positives here — do not "fix" the wordmark into a UI face, and never use Newsreader for headings or body.

## Layout

One breakpoint: 900px. The shell is a column that alone scrolls its content (100dvh, overflow hidden): a 56px paper header bar at every width, and beneath it — above 900px — a 48px paper nav row of text tabs over a 1px bottom rule; below 900px the header keeps its place and a 64px bottom tab bar (plus safe-area inset) takes over navigation. The content column is capped at 1200px (`--minerva-shell-page-max`), centred, padded 24px on desktop and 16px on mobile.

The dashboard board is one surface panel stacked in reading order: the headline distance bar, the four-dot legend, the two segmented thermometers, the manually-set list, and a mono today-stamp foot. The task board composes in four columns of `minmax(240px, 1fr)` and fills the shell's height at ≥900px (each column scrolls under its sticky head); below 900px it gives way to a Bits UI tab strip. Tables are semantic with visually hidden headers and stack into labelled cards below 900px. Wide content scrolls sideways inside its own box (`.h-scroll`); the page never grows sideways.

Spacing runs on a 4px base grid (scale steps 4/8/12/16/20/24/32/48). Control height is one density token, `--minerva-control-h`: 44px (the touch target) by default, 36px from the 900px breakpoint up — a dense working tool on desktop, thumb-safe below. Buttons, text inputs, pickers and listbox rows take their height from the token (flex centring, no vertical padding); icon-only squares (card move control, avatar button, password toggle) keep their 44px square at every width.

### Named Rules
**The Poster-Stock Chrome Rule.** The header and nav sit on the page's own stock — paper in light, deep green-slate in dark — and follow the colour scheme like everything else. There is no always-ink chrome. Dark mode follows the OS (`prefers-color-scheme` via the `.dark` class) unless the account menu pins it: its Appearance segmented control (System / Light / Dark) persists `minerva-theme` to localStorage, the pre-paint script in `app.html` applies the stored choice before first paint, and System restores live OS-following.

## Elevation & Depth

Flat by tonal layering: ground, panel and ink are three distinct values in each mode, and 1px ink-tinted hairlines do most of the separation. The riso medium forbids effects — shadows appear exactly twice: a hairline lift under resting panels, and a soft shadow for floating layers (popovers, menus, the mobile sheet). No hard offset shadows, no ambient glows, no gradients or gloss on anything.

### Shadow Vocabulary
- **Panel lift** (`--minerva-shadow-panel`, `0 1px 3px` ink at 6%): resting board panels, column cards and tables — a hint of separation from the ground, nothing more.
- **Floating layer** (`--minerva-shadow-float`, `0 12px 32px` ink at 14%): dialogs, popovers, menus, listboxes, the side panel and the mobile bottom sheet only.

### Named Rules
**The Flat-By-Default Rule.** Surfaces are flat at rest; the two shadows above are the entire shadow vocabulary. Depth that needs to be louder comes from a fill climbing, not from a drop shadow.

## Shapes

The poster's geometry is round: fully-round dots, chips and fills (`--minerva-radius-pill`, 999px), circular avatars, 10px radii (`--minerva-radius`) on panels, cards, buttons, inputs and floating layers, 8px on interactive items inside menus. The old gate-board square is retired — the status mark softened into the thermometer's own round geometry, and no sharp status shape returns. Borders are 1px ink-tinted (13% ink on paper, 15% paper on dark) throughout; every rule in the system is a hairline — the old 2px spine is gone, replaced under the column heads by the same 1px rule as everywhere else. Browser surfaces (selection, scrollbars) are themed from the palette, never left at defaults.

### Named Rules
**The Hairline-Only Rule.** One weight of line exists: the 1px ink-tinted hairline. Hierarchy comes from fills, tonal steps and the round dots, never from a thickened rule.

## Components

### Buttons
- **Shape:** gently rounded (10px, `--minerva-radius`), min-height `--minerva-control-h` (44px, 36px at ≥900px), built on Bits UI's headless Button (the house rule for all interactive primitives).
- **Primary:** solid Riso Green block with a paper label set at 18px (padding 0 20px, height from the density token); in dark mode the green lifts and the label becomes the dark ground. Hover darkens the block (88% accent mixed with black); active presses down 1px.
- **Secondary:** transparent with a 1px ink-tinted border, ink text at 14.5px/500; hover tightens the border to full ink. The default variant — and the house hover contract the board's cards extend.
- **Ghost:** borderless, 0 10px padding; hover tints the background 6% foreground.
- **Focus / Disabled:** 2px solid green outline with 2px offset; disabled drops opacity to 0.55 and removes pointer events.

### Inputs / Fields
- **Style:** panel background, 1px ink-tinted border, 10px radius, min-height `--minerva-control-h` (44px, 36px at ≥900px), 15px text; placeholder in slate.
- **Focus:** 2px green outline plus the border moving to green — a ring, not a glow.
- **Invalid:** `aria-invalid` moves the border to the accent (error *copy* uses the error-text colour; see Colors).

### Avatar
Initials in a solid accent circle with on-accent ink, set in the mono figure face — the person form of the poster's round geometry. Two sizes: 24px (list rows, detail owner cells) and 30px (header chip, account sheet). Initials: two words or more give first + last initial, anything else the first two letters, uppercased. The mark is decorative — the name beside it (or the consumer's own label) carries the meaning. `ui/Avatar.svelte`.

### Navigation
- **Header bar (all widths):** paper stock in both modes; wordmark left, account control right. On desktop the user chip (30px Avatar — a solid accent circle with on-accent mono initials — name at 13px/500, role in small caps) opens a Bits UI Popover with disclosure semantics (aria-expanded on the trigger, Escape/outside-click closing, focus return); below 900px the chip gives way to an avatar button opening the bottom sheet.
- **Nav row (desktop, ≥900px):** a 48px paper strip with a 1px bottom rule; text-only tabs at 14px in slate — hover moves to ink; the active tab holds ink at weight 600 and wears the hand-drawn marker underline in the brand green (`.hand-underline`, a masked wobbly stroke whose colour tracks a token). Two nav landmarks ("Primary" and "Admin"); the single Admin entry appears for admins only, set off by extra air rather than a label.
- **Mobile (<900px):** a 64px bottom tab bar on the panel surface (icon over a 10.5px label, plus an Admin tab for admins; active is ink at 600 with the icon in green); the avatar button opens a bottom sheet (Bits UI Dialog) with account details, admin entry and sign out.

### Status Dot & Label (signature)
A filled 10px round dot in the status hue beside an ink small-caps label (11px/600, line-height 1, tracked .08em, uppercase). On Track green, At Risk ochre, Off Track riso red, Complete = ink (paper in dark). The dot is `aria-hidden`; the words carry the meaning for assistive tech. Never recolour the label to match the dot.

**Task Board column heads (the same signature on /tasks).** Each column head carries the dot beside its small-caps label and mono total in a ramp that reads as work filling: **Backlog** = the hollow dot (1px ink-line ring — the one documented exception to "filled": nothing has gone in yet), **To do** = slate, **In progress** = the On Track green, **Done** = the Complete ink. Green appears exactly once on the board, on the column where work is live; the words still carry the meaning and pen-blue stays reserved for hand-set rows — the task ramp borrows no health hues beyond green and adds none.

### Thermometer Fill (signature)
The product's signature move: a fully-round track with a bar driven by `--pct` and tinted by `--fill` (`base.css` `.fill` / `.fill-bar`). The fill takes the effective status hue — on-track keeps the default green, at-risk ochre, off-track red, complete settles to ink. Three heights: 16px for the dashboard headline and composition bars, 12px standard, 7px slim (`.fill--slim`) for table rows. The bar animates its width over 0.3s ease-out; a real percent always has words beside it (`.prog` pairs the slim fill with a "3 of 10 tasks — 30%" mono line, the bar `aria-hidden`; a lone bar carries `role="img"` with a full aria-label). Fills are driven by real counts only — milestone percents from task counts, the headline goal bar by elapsed share of its start→target window — never decorative.

### Dashboard Big Read (signature screen)
The dashboard panel opens on the term's next dated commitment as one wide fill climbing toward its date flag (the soonest dated, unsettled item headlines; completed work is settled, never climbing), the four status dots as a legend, then one segmented composition thermometer per entity type — each segment's width the true share of that type's real status counts (min segment 6px, 2px panel seams between), the total as a 22px mono figure with an optional pen-marked "N by hand". Below: the manually-set list — pen-marked rows on a 10% pen-blue wash with the computed status in mono — and today's stamp in mono small caps at the panel foot. Milestone list and detail rows carry the same language at 7px slim fills.

### Hand-Set Row (signature)
A manually-set row keeps the pen-blue hold: a faint wash (`--minerva-manual-wash` — pen 10% over the panel in light, 13% in dark), the HoldMark's hand-drawn 20px pen stroke before the title, and the status as its normal dot-and-label with the automatic status alongside in small mono ("computed On Track"). The row is how a reader sees that a person touched this — computed progress looks like progress (green/ochre/red/ink), human touches look like human touches (pen).

### Task Board Column
A rounded 10px column card of the /tasks board: the small-caps head (round dot + label + mono total) sits over the 1px hairline; cards on the ground tint inside the panel carry the title — underlined on hover, it is the card's only route to the detail page — the milestone tag (flag glyph + title in the meta row's muted slate sans, never mono, truncated before it wraps), the mono due date, the assignee and the neutral Blocked badge. A successful move answers with a one-shot Undo row in the notice slot — surface, hairline, one ghost action; the undo re-runs the move path and is itself undoable once. The ⋮ control on a card opens the Move menu: dots mean menu; direction glyphs never double as the affordance for navigation. Cards are quiet at rest and answer under the pointer: the hairline tightens to full ink on hover (the Secondary-button treatment extended), the ⋮ rises to ink with it, and a movable card carries the grab cursor — the drag surface says so. The board's one authored moment is the landing: after a move or create the card takes a 700ms ink wash that fades back while the column scrolls the shortest distance that brings it into view; reduced-motion drops it. Below 900px the column grid gives way to a tab strip wearing the round dots and the active tab's hand-marker underline; the panel's own column head is hidden there — the tab already wears the identity.

### Page Header
Bricolage title (27px/700 desktop, 21px mobile) over an optional one-line description in 13.5–14.5px slate, with actions top-right when the role allows them; wraps on narrow screens. Pages that have no permitted action render no action slot at all.

### Wordmark (signature)
Official artwork from `/static` — path-based SVG (lowercase "minerva" in Newsreader with the v drawn as a green swoosh tick), never retyped in CSS. The favicon is the tick alone. The mark renders at 21px in the header bar at every width and 28px on auth screens; the artwork now sits on paper stock and follows dark mode by swapping to its reversed variant (`html.dark`). Clear space is half the height of the lowercase n on every side, scaling with the logo; minimum size 96px on screen. Never stretch, rotate, outline or add effects.

## Do's and Don'ts

### Do:
- **Do** take every colour from the `--minerva-*` tokens (light + `.dark`); stylesheets hold tokens only — no raw colours in component CSS.
- **Do** render status as a filled 10px round dot beside an ink small-caps label, per The Round-Dot Rule.
- **Do** render any real percentage as a rounded fill bar tinted by effective status, always with its numbers in words (a `.prog` line or an aria-label), per the thermometer language.
- **Do** set every count, date and stamp in Spline Sans Mono with tabular figures (the `.fig` utility), and keep prose (milestone tags, names) in the slate sans.
- **Do** keep the primary action a solid Riso Green block with a paper label at 18px+, inverting per the dark tokens.
- **Do** use pen-blue (#2C5AA0 / #7EA6E8) only on rows a person set by hand — HoldMark stroke plus faint row wash, with the computed status shown alongside.
- **Do** mark the active tab with the hand-drawn green marker underline (`.hand-underline`, colour via `--hu-color`), never a hard ink bar.
- **Do** keep chrome on the poster's stock and follow `prefers-color-scheme` (no toggle, no storage).
- **Do** use Bits UI for any new interactive primitive and style it on the tokens; keep wrapper component props stable.
- **Do** honour `prefers-reduced-motion` — the base layer already kills all animation and transition under it, including the card-landing wash and the fill-width transition.

### Don't:
- **Don't** set status text in the status hue; the words stay ink or slate and the dot carries the colour.
- **Don't** use pen-blue for anything other than the hand-set mark — never as accent, link, warning or decoration (The Hand-Set Rule).
- **Don't** reintroduce sharp status squares or the old 2px ink spine; dots are round and every rule is a 1px hairline.
- **Don't** use gradients, glass, gloss, glows or hard offset shadows; the two-entry shadow vocabulary is closed and ink sits flat.
- **Don't** drive a fill bar from anything but real data (task counts, elapsed window share); a decorative progress bar breaks the one promise the world makes.
- **Don't** use Newsreader outside the wordmark — no serif display, headings or body in it (The Wordmark-Only Newsreader Rule); detector "overused font" warnings on the wordmark are false positives.
- **Don't** recolour, stretch, rotate, outline or retype the wordmark, or redraw the tick on its own; its only colour is the green tick.
- **Don't** build a manual dark-mode toggle or persist a theme choice — OS scheme only.
