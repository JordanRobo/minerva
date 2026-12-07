<script lang="ts">
	import { Collapsible, Popover, Separator, Tooltip } from 'bits-ui';
	import Button from '#lib/components/ui/Button.svelte';
	import Banner from '#lib/components/ui/Banner.svelte';
	import Field from '#lib/components/ui/Field.svelte';
	import FormAlert from '#lib/components/ui/FormAlert.svelte';
	import Select from '#lib/components/ui/Select.svelte';
	import Combobox from '#lib/components/ui/Combobox.svelte';
	import PageHeader from '#lib/components/ui/PageHeader.svelte';
	import PageSkeleton from '#lib/components/ui/PageSkeleton.svelte';
	import ConfirmDialog from '#lib/components/ui/ConfirmDialog.svelte';
	import LinkDialog from '#lib/components/ui/LinkDialog.svelte';
	import SidePanel from '#lib/components/ui/SidePanel.svelte';
	import EmptyState from '#lib/components/states/EmptyState.svelte';
	import ErrorState from '#lib/components/states/ErrorState.svelte';
	import AccessDenied from '#lib/components/states/AccessDenied.svelte';
	import BoardColumn from '#lib/components/board/BoardColumn.svelte';
	import StatusMark from '#lib/components/ui/StatusMark.svelte';
	import HoldMark from '#lib/components/ui/HoldMark.svelte';
	import Avatar from '#lib/components/ui/Avatar.svelte';
	import type { Task } from '#lib/server/api';
	import { can } from '#lib/permissions';
	import type { PageProps } from './$types';

	// The first PageHeader is the page's own h1 and document title; the
	// later demos reuse the title so the tab doesn't change mid-page.
	let { data } = $props();
	const canEdit = $derived(can(data.user.role, 'edit'));

	let confirmOpen = $state(false);
	let linkOpen = $state(false);
	let sideOpen = $state(false);
	let sideBusy = $state(false);
	let sideName = $state('');
	let busyConfirmOpen = $state(false);
	let busyInFlight = $state(false);
	let errorConfirmOpen = $state(false);
	let errorConfirmError = $state<string | null>(null);
	let errorConfirmTries = $state(0);
	let fieldName = $state('');

	const GALLERY_ROLES = [
		{ value: 'read_only', label: 'Read-only' },
		{ value: 'staff', label: 'Staff' },
		{ value: 'admin', label: 'Administrator' }
	];
	const GALLERY_LONG = [
		{ value: 'a', label: 'A very long option label that needs to truncate gracefully' },
		{ value: 'b', label: 'Another lengthy label, wider than the trigger is' },
		{ value: 'c', label: 'Short one for contrast' }
	];
	let galleryRole = $state('staff');
	let galleryRoleOpen = $state('admin');
	let gallerySelectOpen = $state(true);
	let galleryLong = $state('a');

	// Combobox demos: the page owns the "search" like a real consumer —
	// cbSearch stands in for a debounced server fetch (400 ms), so the
	// loading row and the server-driven contract are demoable offline.
	const GALLERY_TASK_PICKS = [
		{ value: 'pick-schedule', label: 'Draft the term schedule', description: 'Due Fri · Ada Lovelace' },
		{ value: 'pick-kits', label: 'Order the new lab kits', description: 'Due next week · Grace Hopper' },
		{ value: 'pick-reading', label: 'Set up the reading corner', description: 'No due date' },
		{
			value: 'pick-hall',
			label: 'Book the hall for the winter concert and confirm the sound crew',
			description: 'A deliberately long label to show the truncation'
		},
		{ value: 'pick-reports', label: 'Print the progress reports' }
	];
	const GALLERY_PICKS_PLAIN = GALLERY_TASK_PICKS.map((o) => ({ value: o.value, label: o.label }));
	let cbValue = $state('');
	let cbQuery = $state('');
	let cbOptions = $state(GALLERY_TASK_PICKS);
	let cbLoading = $state(false);
	let cbTimer: ReturnType<typeof setTimeout> | undefined;
	let cbPlainValue = $state('');
	let cbLoadingOpen = $state(true);
	function cbSearch(q: string) {
		cbLoading = true;
		clearTimeout(cbTimer);
		cbTimer = setTimeout(() => {
			cbOptions = GALLERY_TASK_PICKS.filter((o) =>
				o.label.toLowerCase().includes(q.toLowerCase())
			);
			cbLoading = false;
		}, 400);
	}
	function cbSwap() {
		// Drops the picked item from the list — the input must still show its
		// label (resolvability survives an options swap under the selection).
		cbOptions = GALLERY_TASK_PICKS.slice(0, 1);
	}

	const GALLERY_TASKS: Task[] = [
		{
			id: 'gallery-task-1',
			milestone_id: null,
			title: 'Draft the term schedule',
			description: null,
			status: 'to_do',
			is_blocked: false,
			target_date: '2026-12-04',
			assignee: { id: 'gallery-user-1', display_name: 'Ada Lovelace', active: true },
			created_at: '2026-11-20T09:00:00Z',
			updated_at: '2026-11-20T09:00:00Z'
		},
		{
			id: 'gallery-task-2',
			milestone_id: null,
			title: 'Order the new lab kits',
			description: null,
			status: 'to_do',
			is_blocked: true,
			target_date: null,
			assignee: { id: 'gallery-user-2', display_name: 'Grace Hopper', active: false },
			created_at: '2026-11-21T09:00:00Z',
			updated_at: '2026-11-21T09:00:00Z'
		},
		{
			id: 'gallery-task-3',
			milestone_id: null,
			title: 'Set up the reading corner',
			description: null,
			status: 'to_do',
			is_blocked: false,
			target_date: null,
			assignee: null,
			created_at: '2026-11-22T09:00:00Z',
			updated_at: '2026-11-22T09:00:00Z'
		}
	];
</script>

<PageHeader
	title="Components"
	description="Every shared component on one page — check light and dark, and resize to 380, 768 and 1280."
>
	{#snippet secondary()}
		<Button variant="secondary">Secondary action</Button>
	{/snippet}
	{#snippet actions()}
		{#if canEdit}
			<Button variant="primary">Primary action</Button>
		{/if}
	{/snippet}
</PageHeader>

<section class="section">
	<h2>Page header — Read-only variant (no primary action is passed)</h2>
	<PageHeader
		title="Read-only page"
		description="Only the secondary action is passed."
		documentTitle="Components · Minerva"
	>
		{#snippet secondary()}
			<Button variant="secondary">Secondary action</Button>
		{/snippet}
	</PageHeader>
</section>

<section class="section">
	<h2>Page header — title only</h2>
	<PageHeader title="Title only" documentTitle="Components · Minerva" />
</section>

<section class="section">
	<h2>Button</h2>
	<div class="row">
		<Button variant="primary">Primary</Button>
		<Button variant="secondary">Secondary</Button>
		<Button variant="ghost">Ghost</Button>
		<Button variant="primary" disabled>Disabled</Button>
		<Button variant="secondary" href="/goals">As a link</Button>
		<Button variant="ghost" href="/goals" disabled>Disabled link</Button>
	</div>
</section>

<section class="section">
	<h2>StatusMark &amp; HoldMark</h2>
	<p class="demo-note">
		The design system's signature (Dot-Beside-the-Label): a solid 10×10 riso round in the status hue — On Track green, At Risk ochre, Off
		Track red, Complete in ink itself (paper in dark mode) — beside an ink small-caps label; the words are never coloured. The HoldMark is the
		hand-set mark: a pen-blue pen stroke meaning a person set this by hand (screen readers get "Set by hand"). Check both against light and dark.
	</p>
	<div class="row">
		<StatusMark status="on_track" />
		<StatusMark status="at_risk" />
		<StatusMark status="off_track" />
		<StatusMark status="complete" />
	</div>
	<div class="row held-row">
		<span><HoldMark /> <StatusMark status="on_track" /></span>
		<span><HoldMark /> <StatusMark status="at_risk" /></span>
		<span><HoldMark /> <StatusMark status="off_track" /></span>
		<span><HoldMark /> <StatusMark status="complete" /></span>
	</div>
</section>

<section class="section">
	<h2>Avatar</h2>
	<p class="demo-note">
		The person mark (audit A5): initials drawn from a display name (two words → first + last initial, one word → first two letters) in a solid
		accent circle with on-accent mono ink, at the two shared sizes 24 and 30. Decorative — the name beside it carries the meaning; the header's
		user chip uses the 30px mark. Check both sizes against light and dark.
	</p>
	<div class="row">
		<Avatar name="Ada Lovelace" size={24} />
		<Avatar name="Ada Lovelace" size={30} />
		<Avatar name="Grace Brewster Murray Hopper" size={24} />
		<Avatar name="Katherine" size={24} />
	</div>
</section>

<section class="section">
	<h2>Field</h2>
	<p class="demo-note">Label (Bits UI Label) + input. Clicking the label focuses its input; the password field's eye toggle flips type and aria-pressed; the hint and error fields wire their messages in via aria-describedby / aria-invalid.</p>
	<div class="field-demo">
		<Field id="gallery-field-name" label="Full name" bind:value={fieldName} />
		<Field id="gallery-field-pass" label="Password" input="password" autocomplete="new-password" />
		<Field id="gallery-field-hint" label="Display name" hint="Shown next to your avatar." value="Ada Lovelace" />
		<Field id="gallery-field-error" label="Email" error="That doesn't look like an email address." value="ada@" />
	</div>
</section>

<section class="section">
	<h2>Select</h2>
	<p class="demo-note">
		Bits UI Select: click or Enter/Space opens the listbox, arrow keys move the highlight, Enter/Space chooses, Escape closes (focus never leaves the trigger), and typing a letter jumps to that option. The second one starts open; the third is disabled; the fourth has long labels.
	</p>
	<div class="select-demo">
		<Select bind:value={galleryRole} options={GALLERY_ROLES} aria-label="Gallery role" />
		<Select
			bind:value={galleryRoleOpen}
			bind:open={gallerySelectOpen}
			options={GALLERY_ROLES}
			aria-label="Gallery role, starts open"
		/>
		<Select value="read_only" options={GALLERY_ROLES} aria-label="Gallery role, disabled" disabled />
		<Select bind:value={galleryLong} options={GALLERY_LONG} aria-label="Gallery long labels" />
	</div>
</section>

<section class="section">
	<h2>Combobox</h2>
	<p class="demo-note">
		Bits UI Combobox: server-driven — the page owns the options and the search;
		the component never filters. Typing opens the list and fires the search (this
		demo fakes a 400 ms fetch, so the loading row is visible); picking writes the
		label into the input, retyping clears the selection until a new pick; clicking
		"Simulate server refresh" swaps the option list under the current selection —
		the chosen label stays. Escape closes with focus staying on the input. The
		second one is static (no search wired — typing keeps the same list) with long
		labels; the third starts open while loading; the fourth is disabled. Type "zzz"
		in the first to see the empty state.
	</p>
	<div class="select-demo">
		<label for="gallery-combobox-task">Related task</label>
		<Combobox
			id="gallery-combobox-task"
			bind:value={cbValue}
			bind:query={cbQuery}
			options={cbOptions}
			loading={cbLoading}
			onsearch={cbSearch}
			placeholder="Search tasks…"
			emptyText="No matching tasks."
		/>
		<p class="combo-readout">bound value: {cbValue || '(empty)'}</p>
		<div>
			<Button variant="secondary" onclick={cbSwap}>Simulate server refresh</Button>
		</div>
		<Combobox
			aria-label="Related task, static options"
			bind:value={cbPlainValue}
			options={GALLERY_PICKS_PLAIN}
			placeholder="No search wired; long labels truncate"
		/>
		<Combobox
			aria-label="Related task, loading"
			options={[]}
			loading={true}
			bind:open={cbLoadingOpen}
			placeholder="Starts open, loading"
		/>
		<Combobox aria-label="Related task, disabled" options={[]} placeholder="Disabled" disabled />
	</div>
</section>

<section class="section">
	<h2>Banner</h2>
	<Banner>Something worth knowing, in one plain sentence.</Banner>
	<Banner dismissible>This notice can be dismissed — with the button or the keyboard.</Banner>
</section>

<section class="section">
	<h2>FormAlert</h2>
	<p class="demo-note">
		Form-level error message: role="alert" and tabindex="-1" let a failed submit move focus here; the copy carries the semantic error colour, with the icon and the accent left border keeping the signal from ever resting on colour alone.
	</p>
	<FormAlert>That email is already taken. Try signing in instead.</FormAlert>
</section>

<section class="section">
	<h2>EmptyState — with the primary action (shown to staff and admin only)</h2>
	{#if canEdit}
		<EmptyState icon="goal" title="Goals will appear here" message="This page is on its way.">
			{#snippet actions()}
				<Button variant="primary">New goal</Button>
			{/snippet}
		</EmptyState>
	{:else}
		<EmptyState icon="goal" title="Goals will appear here" message="Ask a staff member to add one." />
	{/if}
</section>

<section class="section">
	<h2>EmptyState — without actions</h2>
	<EmptyState icon="task" title="Tasks will appear here" message="This page is on its way." />
</section>

<section class="section">
	<h2>ErrorState — with retry</h2>
	<ErrorState onretry={() => {}} />
</section>

<section class="section">
	<h2>AccessDenied</h2>
	<AccessDenied message="This area is only for administrators." />
</section>

<section class="section">
	<h2>ConfirmDialog</h2>
	<Button variant="secondary" onclick={() => (confirmOpen = true)}>Open a confirm dialog</Button>
	<ConfirmDialog
		open={confirmOpen}
		title="Delete this item?"
		message="This can't be undone. The person or thing is gone for good."
		confirmLabel="Delete"
		onConfirm={() => (confirmOpen = false)}
		onClose={() => (confirmOpen = false)}
	/>
</section>

<section class="section">
	<h2>ConfirmDialog — refuses to close while busy</h2>
	<Button variant="secondary" onclick={() => (busyConfirmOpen = true)}>
		Open a confirm that saves for two seconds
	</Button>
	<ConfirmDialog
		open={busyConfirmOpen}
		title="Save this change?"
		message="The save takes two seconds. While it is in flight, Escape, the backdrop and Cancel must not close the dialog."
		confirmLabel="Save"
		busy={busyInFlight}
		onConfirm={() => {
			busyInFlight = true;
			setTimeout(() => {
				busyInFlight = false;
				busyConfirmOpen = false;
			}, 2000);
		}}
		onClose={() => (busyConfirmOpen = false)}
	/>
</section>

<section class="section">
	<h2>ConfirmDialog — error state</h2>
	<Button
		variant="secondary"
		onclick={() => {
			errorConfirmError = null;
			errorConfirmTries = 0;
			errorConfirmOpen = true;
		}}
	>
		Open a confirm that fails once
	</Button>
	<ConfirmDialog
		open={errorConfirmOpen}
		title="Delete this item?"
		message="The first attempt fails and shows the error below; the second succeeds."
		confirmLabel="Delete"
		error={errorConfirmError}
		onConfirm={() => {
			if (errorConfirmTries === 0) {
				errorConfirmTries = 1;
				errorConfirmError = 'Something went wrong. Try again.';
			} else {
				errorConfirmOpen = false;
			}
		}}
		onClose={() => (errorConfirmOpen = false)}
	/>
</section>

<section class="section">
	<h2>LinkDialog</h2>
	<Button variant="secondary" onclick={() => (linkOpen = true)}>Open a link dialog</Button>
	<LinkDialog
		open={linkOpen}
		title="Invitation link"
		link="/accept-invite?token=00000000-0000-4000-8000-000000000000"
		finePrint="It stops working on 20 Oct 2026, 3:45 pm. It will not be shown again."
		note="Email isn't set up on this server, so copy this link and send it to someone@example.com yourself."
		emailedTo={null}
		onClose={() => (linkOpen = false)}
	>
		Share this link with <strong>someone@example.com</strong>. When they open it, they set a password and are
		signed in straight away.
	</LinkDialog>
</section>

<section class="section">
	<h2>SidePanel</h2>
	<p class="demo-note">
		A right-edge sheet on Bits UI Dialog: it slides in from the right (the animation keys on data-state, so reduced motion skips it), focus moves to the first field and returns to this button when it closes. While busy — two seconds after Save — Escape, the backdrop and the close button refuse to close it.
	</p>
	<Button variant="secondary" onclick={() => (sideOpen = true)}>Open a side panel</Button>
	<SidePanel
		bind:open={sideOpen}
		title="Add something"
		description="It lands in the usual place, in the usual order."
		busy={sideBusy}
		onClose={() => {}}
	>
		<Field id="gallery-side-name" label="Name" bind:value={sideName} placeholder="What is it?" />
		{#snippet footer()}
			<Button variant="secondary" disabled={sideBusy} onclick={() => (sideOpen = false)}>Cancel</Button>
			<Button
				variant="primary"
				disabled={sideBusy}
				onclick={() => {
					sideBusy = true;
					setTimeout(() => {
						sideBusy = false;
						sideOpen = false;
					}, 2000);
				}}
			>
				Save
			</Button>
		{/snippet}
	</SidePanel>
</section>

<section class="section">
	<h2>Tooltip</h2>
	<p class="demo-note">Opens on hover (after a short delay) and straight away on keyboard focus; it closes when the pointer leaves or the trigger blurs.</p>
	<div class="row">
		<Tooltip.Root>
			<Tooltip.Trigger>
				{#snippet child({ props })}
					<Button variant="secondary" {...props}>Hover or focus me</Button>
				{/snippet}
			</Tooltip.Trigger>
			<Tooltip.Content side="top" sideOffset={6}>
				<span class="minerva-tooltip" role="tooltip">A short explanation, on hover and on keyboard focus.</span>
			</Tooltip.Content>
		</Tooltip.Root>

		<!-- The People-screen pattern: a disabled button inside a focusable
		     wrapper — the button stays inert, the span takes hover/focus. -->
		<Tooltip.Root>
			<Tooltip.Trigger>
				{#snippet child({ props })}
					<span class="disabled-tip" aria-labelledby="gallery-disabled-btn" {...props}>
						<Button id="gallery-disabled-btn" variant="secondary" disabled>Disabled action</Button>
					</span>
				{/snippet}
			</Tooltip.Trigger>
			<Tooltip.Content side="top" sideOffset={6}>
				<span class="minerva-tooltip" role="tooltip">This one is disabled on purpose — the tooltip still works.</span>
			</Tooltip.Content>
		</Tooltip.Root>
	</div>
</section>

<section class="section">
	<h2>Popover</h2>
	<p class="demo-note">
		Disclosure semantics (aria-expanded on the trigger, not role="menu"): click or Enter/Space opens it; Escape and outside clicks close it and return focus to the trigger.
	</p>
	<Popover.Root>
		<Popover.Trigger>
			{#snippet child({ props })}
				<Button variant="secondary" {...props}>Open a popover</Button>
			{/snippet}
		</Popover.Trigger>
		<Popover.Content side="top" align="start" sideOffset={8} trapFocus={false}>
			{#snippet child({ props, wrapperProps })}
				<div {...wrapperProps}>
					<div class="gallery-popover" {...props}>
						<p class="gp-title">A small panel</p>
						<p class="gp-body">Placed by floating-ui and styled from tokens, like the header user menu.</p>
					</div>
				</div>
			{/snippet}
		</Popover.Content>
	</Popover.Root>
</section>

<section class="section">
	<h2>Collapsible</h2>
	<p class="demo-note">
		The SSO help pattern: click or Enter/Space on the trigger toggles it; aria-expanded follows the state and the content is hidden (not just visually) while closed.
	</p>
	<Collapsible.Root>
		{#snippet child({ props })}
			<div {...props}>
				<Collapsible.Trigger>
					{#snippet child({ props })}
						<button {...props} class="gallery-help-trigger">How group rules work</button>
					{/snippet}
				</Collapsible.Trigger>
				<Collapsible.Content>
					<ul class="gallery-help-list">
						<li>First line of the help text, shown while open.</li>
						<li>Second line — hidden from the DOM (and screen readers) while closed.</li>
					</ul>
				</Collapsible.Content>
			</div>
		{/snippet}
	</Collapsible.Root>
</section>

<section class="section">
	<h2>Separator</h2>
	<p class="demo-note">
		The header / user-sheet rule (role="separator"), and the login "or" divider (decorative, inside an aria-hidden wrapper).
	</p>
	<Separator.Root>
		{#snippet child({ props })}
			<div {...props} class="gallery-rule"></div>
		{/snippet}
	</Separator.Root>
	<div class="divider-demo" aria-hidden="true">
		<Separator.Root decorative>
			{#snippet child({ props })}
				<div {...props} class="gallery-divider-line"></div>
			{/snippet}
		</Separator.Root>
		<span>or</span>
		<Separator.Root decorative>
			{#snippet child({ props })}
				<div {...props} class="gallery-divider-line"></div>
			{/snippet}
		</Separator.Root>
	</div>
</section>

<section class="section">
	<h2>PageSkeleton</h2>
	<PageSkeleton />
</section>

<section class="section">
	<h2>h-scroll — wide content scrolls in its own box</h2>
	<div class="h-scroll">
		<div class="wide">
			<p>Boards and timelines are wider than the page. They scroll sideways here; the page itself never moves.</p>
		</div>
	</div>
</section>

<section class="section">
	<h2>BoardColumn — task board column</h2>
	<p class="demo-note">
		One column of the /tasks board (4.1): small-caps head with its status square and total, cards in server order (due date in tabular mono, deactivated assignees marked), the neutral Blocked badge (icon plus text, never colour alone), and the Show more footer while pages remain. The second column is empty.
	</p>
	<div class="boardcol-demo">
		<div class="boardcol-slot">
			<BoardColumn label="To do" status="to_do" id="gallery-board-col" tasks={GALLERY_TASKS} total={4} onshowmore={() => {}} />
		</div>
		<div class="boardcol-slot">
			<BoardColumn label="Done" status="done" id="gallery-board-col-empty" tasks={[]} total={0} onshowmore={() => {}} />
		</div>
	</div>
</section>

<style>
	.section {
		margin-top: var(--minerva-space-7);
	}

	.section h2 {
		margin: 0 0 var(--minerva-space-3);
		font-size: 20px;
	}

	.row {
		display: flex;
		align-items: center;
		gap: 10px;
		flex-wrap: wrap;
	}

	.field-demo {
		display: flex;
		flex-direction: column;
		gap: var(--minerva-space-4);
		max-width: 360px;
	}

	.select-demo {
		display: flex;
		flex-direction: column;
		gap: var(--minerva-space-3);
		max-width: 360px;
	}

	.combo-readout {
		margin: calc(var(--minerva-space-3) * -1) 0 0;
		font-size: 13px;
		color: var(--minerva-fg-muted);
	}

	.demo-note {
		margin: 0 0 var(--minerva-space-3);
		font-size: 14px;
		color: var(--minerva-fg-muted);
		max-width: 60ch;
	}

	/* Placed by Bits UI floating-ui (side="top" align="start"); the wrapper
	   inherits this z-index from the content's computed style. */
	.gallery-popover {
		width: 240px;
		z-index: 40;
		background: var(--minerva-surface);
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
		box-shadow: var(--minerva-shadow-float);
		padding: var(--minerva-space-3);
	}

	.gp-title {
		margin: 0 0 4px;
		font-size: 14.5px;
		font-weight: 600;
		color: var(--minerva-fg);
	}

	.gp-body {
		margin: 0;
		font-size: 13.5px;
		color: var(--minerva-fg-muted);
	}

	/* Same look as the SSO page's .help-trigger (native button resets). */
	.gallery-help-trigger {
		cursor: pointer;
		font-size: 14.5px;
		font-weight: 500;
		font-family: inherit;
		color: inherit;
		background: none;
		border: 0;
		padding: 0;
		text-align: left;
	}

	.gallery-help-list {
		margin: 10px 0 0;
		padding-left: 20px;
		display: grid;
		gap: 6px;
		font-size: 13.5px;
		color: var(--minerva-fg-muted);
	}

	/* Same look as the shell's .rule and the login page's divider lines. */
	.gallery-rule {
		border: 0;
		border-top: var(--minerva-border-w) solid var(--minerva-border);
		margin: 10px 0;
	}

	.divider-demo {
		display: flex;
		align-items: center;
		gap: 10px;
		font-size: 12px;
		color: var(--minerva-fg-muted);
		max-width: 360px;
		margin-top: var(--minerva-space-4);
	}

	.gallery-divider-line {
		flex: 1;
		height: var(--minerva-border-w);
		background: var(--minerva-border);
	}

	.wide {
		width: 1600px;
		padding: 20px 24px;
	}

	.boardcol-demo {
		display: flex;
		gap: var(--minerva-space-4);
		flex-wrap: wrap;
		align-items: flex-start;
	}

	.boardcol-slot {
		width: 300px;
		max-width: 100%;
	}

	/* The with-hold variants sit on their own line under the plain marks. */
	.held-row {
		margin-top: var(--minerva-space-3);
	}

	.held-row > span {
		display: inline-flex;
		align-items: center;
		gap: var(--minerva-space-2);
	}
</style>
