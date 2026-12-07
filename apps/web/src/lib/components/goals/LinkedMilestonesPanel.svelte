<script lang="ts">
	import { tick } from 'svelte';
	import Button from '../ui/Button.svelte';
	import Combobox from '../ui/Combobox.svelte';
	import FormAlert from '../ui/FormAlert.svelte';
	import StatusMark from '../ui/StatusMark.svelte';
	import HoldMark from '../ui/HoldMark.svelte';
	import { apiRequest } from '#lib/api';
	import type { Milestone, MilestonePage } from '#lib/server/api';
	import { statusLabel } from '#lib/status';
	import { fmtDate, personLabel } from '#lib/format';
	import { goalLinkErrorMessage } from '#lib/goal-links';

	// Roadmap 4.4 step 2: the goal detail page's linked-milestones panel — the
	// same containment pattern as the milestone detail's panels (its own fetch,
	// its own states; a failed read never fails the page). Rows reuse the
	// milestones list's table pattern: hidden headers, manual rows tinted,
	// stacking into labelled cards below 900px. Progress is figures only.
	// Roadmap 4.4 step 5 adds the write side for edit roles: a Combobox add
	// form linking milestones through the idempotent body-less PUT (3.4), and a
	// per-row Unlink (no confirm — linking again is the undo). Every success
	// ends with `onchanged` so the page re-reads the goal: a link or unlink
	// recomputes its rollup server-side (D19), and no progress snapshot fires
	// (D5). Read-only sees exactly the step 2 panel — zero new nodes.
	const PAGE_SIZE = 50;

	let {
		goalId,
		canEdit = false,
		busy = $bindable(false),
		disabled = false,
		onchanged,
		onmissing,
		onannounce,
		onnotice,
		...rest
	}: {
		goalId: string;
		canEdit?: boolean;
		/** One link/unlink request in flight (the page's shared interlock). */
		busy?: boolean;
		/** The page holds the write controls while it edits, saves, picks an
		 *  owner or sets an override. Controls disable, never hide. */
		disabled?: boolean;
		/** Called after every successful link/unlink; re-reads the goal. */
		onchanged?: () => Promise<void> | void;
		/** The goal is gone; the page falls through to its not-found state. */
		onmissing?: () => void;
		/** Successes for the page's visually hidden polite live region. */
		onannounce?: (msg: string) => void;
		/** Visible failures for the page's under-header notice region. */
		onnotice?: (msg: string) => void;
	} & Record<string, unknown> = $props();

	let items = $state<Milestone[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let failed = $state(false);
	let moreBusy = $state(false);
	let moreError = $state<string | null>(null);
	let headingEl: HTMLHeadingElement | null = $state(null);

	// A plain counter: it drops stale list responses when the goal id changes
	// mid-flight (the page's pattern).
	let gen = 0;

	// --- add form (the relations panel's shape) ---
	let pickId = $state('');
	let pickQuery = $state('');
	let pickOptions = $state<{ value: string; label: string; description?: string }[]>([]);
	let pickLoading = $state(false);
	let addError = $state<string | null>(null);
	let alertEl: HTMLDivElement | null = $state(null);
	// The picked milestone's title for the announcements: options can be
	// replaced by a later search, so it is captured at pick time.
	let pickTitle = '';
	// The picker's own guards: a timer for the ~250 ms debounce and a plain
	// counter that drops responses the user has already typed past.
	let searchTimer: ReturnType<typeof setTimeout> | undefined;
	let searchGen = 0;

	// Reset + reload keyed on the goal id alone (the RelationPanel lesson).
	$effect(() => {
		items = [];
		moreBusy = false;
		moreError = null;
		addError = null;
		clearPicker(); // also drops a picked label still sitting in the box
		load(goalId);
	});

	// Seed the picker's default list once for an edit role (empty query = first 20).
	$effect(() => {
		if (canEdit) void fetchMilestones('');
	});

	// `silent` reloads without the loading note: after a successful link the
	// rows stay on screen while the list re-reads (no skeleton flash). A failed
	// silent reload still surfaces the in-panel retry like any failed read.
	async function load(id: string, silent = false) {
		const g = ++gen;
		if (!silent) loading = true;
		failed = false;
		const res = await apiRequest<MilestonePage>(
			'GET',
			`/api/goals/${encodeURIComponent(id)}/milestones?limit=${PAGE_SIZE}&offset=0`
		);
		if (g !== gen) return;
		loading = false;
		if (res.ok) {
			items = res.data.items;
			total = res.data.total;
		} else {
			items = [];
			failed = true;
		}
	}

	async function showMore() {
		if (moreBusy || items.length >= total) return;
		const g = gen;
		moreBusy = true;
		moreError = null;
		const res = await apiRequest<MilestonePage>(
			'GET',
			`/api/goals/${encodeURIComponent(goalId)}/milestones?limit=${PAGE_SIZE}&offset=${items.length}`
		);
		moreBusy = false;
		if (g !== gen) return;
		if (res.ok) {
			// Rows can shift pages between requests, so append deduped by id
			// (the milestones list's Show more rule) rather than trusting the
			// offset.
			const seen = new Set(items.map((m) => m.id));
			for (const m of res.data.items) if (!seen.has(m.id)) items.push(m);
			total = res.data.total;
		} else {
			moreError = "Couldn't load more.";
		}
	}

	async function fetchMilestones(q: string) {
		const g = ++searchGen;
		pickLoading = true;
		const res = await apiRequest<MilestonePage>(
			'GET',
			'/api/milestones?limit=20' + (q ? `&q=${encodeURIComponent(q)}` : '')
		);
		if (g !== searchGen) return;
		pickLoading = false;
		// Milestones already known to be linked are never offered. Show more may
		// hide others, so an already-linked pick can still slip through — the
		// PUT is idempotent, so the picker does not try to detect it.
		pickOptions = res.ok
			? res.data.items
					.filter((m) => !items.some((l) => l.id === m.id))
					.map((m) => ({ value: m.id, label: m.title, description: statusLabel(m.status) }))
			: [];
	}

	function pickSearch(q: string) {
		clearTimeout(searchTimer);
		// The server caps q at 100 chars; trim first, then clip.
		const term = q.trim().slice(0, 100);
		searchTimer = setTimeout(() => fetchMilestones(term), 250);
	}

	// Bits keeps the picked label in an internal input box that is write-only
	// from the outside: clear the DOM value and replay the 'input' event so the
	// primitive, the wrapper state and the default list all resync to empty.
	function clearPicker() {
		pickId = '';
		pickQuery = '';
		pickTitle = '';
		const box = document.getElementById('link-milestone') as HTMLInputElement | null;
		if (box && box.value !== '') {
			box.value = '';
			box.dispatchEvent(new Event('input', { bubbles: true }));
		}
	}

	async function focusAlert() {
		await tick();
		alertEl?.focus();
	}

	async function linkMilestone() {
		if (busy || disabled) return;
		addError = null;
		if (pickId === '') {
			addError = 'Choose a milestone to link.';
			await tick();
			document.getElementById('link-milestone')?.focus();
			return;
		}
		busy = true;
		const res = await apiRequest<null>(
			'PUT',
			`/api/goals/${encodeURIComponent(goalId)}/milestones/${encodeURIComponent(pickId)}`
		);
		busy = false;
		if (res.ok) {
			// Captured before the reset: clearPicker() drops the picked title.
			const title = pickTitle || 'the milestone';
			clearPicker();
			const before = total;
			await load(goalId, true);
			// A link of an already-linked milestone is an idempotent no-op that
			// answers 204 like a real one; the list growing is what tells them
			// apart after the re-read.
			onannounce?.(total > before ? `Linked ${title}.` : `${title} is linked.`);
			await onchanged?.();
			document.getElementById('link-milestone')?.focus();
		} else if (res.status === 404 && res.code === 'goal_not_found') {
			onmissing?.();
		} else {
			// The milestone is gone: drop the stale pick so it can't be retried.
			if (res.status === 404) clearPicker();
			addError = goalLinkErrorMessage(res, 'link');
			await focusAlert();
		}
	}

	async function unlink(m: Milestone) {
		if (busy || disabled) return;
		busy = true;
		const res = await apiRequest<null>(
			'DELETE',
			`/api/goals/${encodeURIComponent(goalId)}/milestones/${encodeURIComponent(m.id)}`
		);
		busy = false;
		if (res.ok) {
			// Drop the row locally; the Show-more math follows total.
			items = items.filter((x) => x.id !== m.id);
			total -= 1;
			onannounce?.(`Unlinked ${m.title}.`);
			await onchanged?.();
			await tick();
			headingEl?.focus();
		} else if (res.status === 404 && res.code === 'goal_not_found') {
			onmissing?.();
		} else if (res.status === 404) {
			// The milestone is gone, so its link is gone with it: drop the row
			// and say so (the relations panel's relation_not_found rule).
			items = items.filter((x) => x.id !== m.id);
			total -= 1;
			onnotice?.('That milestone no longer exists.');
		} else {
			onnotice?.(goalLinkErrorMessage(res, 'unlink'));
		}
	}
</script>

<section class="panel" aria-labelledby="linked-milestones-heading" {...rest}>
	<!-- tabindex lets a completed unlink move focus here (the comment-delete
	     pattern); the heading is not in the tab order. -->
	<h2 id="linked-milestones-heading" tabindex="-1" bind:this={headingEl}>
		Milestones
		{#if !loading && !failed}<span class="count fig">{total}</span>{/if}
	</h2>

	<div class="panel-body">
	{#if canEdit}
		<div class="add-fields">
			<div class="add-field">
				<label for="link-milestone">Link a milestone</label>
				<Combobox
					id="link-milestone"
					bind:value={pickId}
					bind:query={pickQuery}
					options={pickOptions}
					loading={pickLoading}
					onsearch={pickSearch}
					onchange={(v) => (pickTitle = pickOptions.find((o) => o.value === v)?.label ?? '')}
					placeholder="Search milestones…"
					emptyText="No milestones match."
					disabled={busy || disabled}
				/>
			</div>
			<Button variant="secondary" disabled={busy || disabled} onclick={linkMilestone}>Link</Button>
		</div>
		{#if addError}
			<div class="add-error">
				<FormAlert bind:ref={alertEl}>{addError}</FormAlert>
			</div>
		{/if}
	{/if}

	{#if loading}
		<p class="panel-note" role="status">Loading milestones…</p>
	{:else if failed}
		<div class="panel-error">
			<FormAlert>Couldn't load the milestones.</FormAlert>
			<Button variant="secondary" onclick={() => load(goalId)}>Try again</Button>
		</div>
	{:else if items.length === 0}
		<p class="none">No milestones linked yet.</p>
	{:else}
		<div class="table-wrap">
			<table>
				<thead class="vh">
					<tr>
						<th scope="col">Milestone</th>
						<th scope="col">Status</th>
						<th scope="col">Progress</th>
						<th scope="col">Target date</th>
						<th scope="col">Owner</th>
						{#if canEdit}<th scope="col">Unlink</th>{/if}
					</tr>
				</thead>
				<tbody>
					{#each items as m (m.id)}
						<tr class:manual={m.status_source === 'manual'}>
							<td data-label="Milestone">
								<span class="mname">
									{#if m.status_source === 'manual'}<HoldMark />{/if}
									<a href="/milestones/{m.id}">{m.title}</a>
								</span>
							</td>
							<td data-label="Status">
								<span class="status-cell">
									<StatusMark status={m.status} />
									{#if m.status_source === 'manual'}
										<span class="computed fig">computed {statusLabel(m.automatic_status)}</span>
									{/if}
								</span>
							</td>
							<td data-label="Progress">
								{#if m.task_counts.total === 0}
									<span class="none">No tasks yet</span>
								{:else}
									<!-- Slim thermo beside the figures (reuses the base .fill
									     system, tinted by the milestone's effective status). -->
									<span
										class="mprog"
										><span
											class="fill fill--slim"
											style={`--pct:${m.percent_complete}%`}
											data-status={m.status}><span class="fill-bar"></span></span
										><span class="fig"
											>{m.task_counts.done} of {m.task_counts.total} tasks -
											{m.percent_complete}%</span
										></span
									>
								{/if}
							</td>
							<td data-label="Target date">
								{#if m.target_date}
									<span class="fig">{fmtDate(m.target_date)}</span>
								{:else}
									<span class="none">No target date</span>
								{/if}
							</td>
							<td data-label="Owner">
								{#if m.owner}
									{personLabel(m.owner)}
								{:else}
									<span class="none">No owner</span>
								{/if}
							</td>
							{#if canEdit}
								<td class="remove">
									<Button
										variant="ghost"
										disabled={busy || disabled}
										onclick={() => unlink(m)}
										aria-label={`Unlink "${m.title}"`}
									>
										Unlink
									</Button>
								</td>
							{/if}
						</tr>
					{/each}
				</tbody>
			</table>
		</div>

		{#if items.length < total}
			<div class="more">
				{#if moreError}
					<p class="more-error">{moreError}</p>
				{/if}
				<Button variant="secondary" disabled={moreBusy} onclick={showMore}>Show more</Button>
			</div>
		{/if}
	{/if}
	</div>
</section>

<style>
	.panel {
		min-width: 0;
		background: var(--minerva-surface);
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
		box-shadow: var(--minerva-shadow-panel);
	}

	/* Head bar (audit B7): full-width bordered heading bar; content in a
	   padded body below. The add form stays under the heading (link flow
	   unchanged). */
	.panel h2 {
		margin: 0;
		padding: 12px 16px;
		border-bottom: var(--minerva-border-w) solid var(--minerva-border);
		font-size: 16px;
	}

	.panel-body {
		padding: var(--minerva-space-4);
	}

	.panel h2:focus-visible {
		outline: 2px solid var(--minerva-accent);
		outline-offset: 2px;
	}

	.count {
		color: var(--minerva-fg-muted);
		font-size: 12.5px;
		font-variant-numeric: tabular-nums;
	}

	.none,
	.panel-note {
		margin: var(--minerva-space-3) 0 0;
		color: var(--minerva-fg-muted);
		font-size: 14.5px;
	}

	.panel-error {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--minerva-space-3);
		margin-top: var(--minerva-space-3);
	}

	/* The add form (the relations panel's shape): picker fills, Link sits at
	   the end; stacked below 900px. */
	.add-fields {
		display: grid;
		gap: var(--minerva-space-3);
		align-items: end;
	}

	@media (min-width: 900px) {
		.add-fields {
			grid-template-columns: minmax(0, 1fr) auto;
		}
	}

	.add-field {
		display: flex;
		flex-direction: column;
		gap: 6px;
		min-width: 0;
	}

	.add-field label {
		font-size: 13px;
		font-weight: 500;
		color: var(--minerva-fg-muted);
	}

	.add-error {
		margin-top: var(--minerva-space-3);
	}

	/* The milestones list's table pattern, unwrapped from its card (the panel
	   already is one); a wide page of rows scrolls inside the panel, never the
	   page. */
	.table-wrap {
		margin-top: var(--minerva-space-3);
		overflow-x: auto;
	}

	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 14.5px;
	}

	th {
		text-align: left;
		font-size: 13px;
		font-weight: 500;
		color: var(--minerva-fg-muted);
		padding: 12px 16px;
		border-bottom: var(--minerva-border-w) solid var(--minerva-border);
		white-space: nowrap;
	}

	td {
		padding: 8px 12px;
		border-bottom: var(--minerva-border-w) solid var(--minerva-border);
		vertical-align: top;
	}

	tbody tr:last-child td {
		border-bottom: 0;
	}

	/* The hand-set hold (DESIGN.md): the manual wash token, the milestones
	   list's manual-row treatment — a person set this status by hand. */
	tr.manual {
		background: var(--minerva-manual-wash);
	}

	.mname {
		display: inline-flex;
		align-items: center;
		gap: var(--minerva-space-2);
		font-weight: 500;
	}

	.mname a:hover {
		text-decoration: underline;
	}

	.status-cell {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 2px;
	}

	/* The "computed …" reference under a hand-set milestone — mono, slate. */
	.computed {
		font-size: 12px;
		font-weight: 500;
		color: var(--minerva-fg-muted);
		white-space: nowrap;
	}

	/* The slim thermo beside the progress figures (base.css .fill system). */
	.mprog {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 132px;
	}

	.mprog .fill {
		flex: 1 1 auto;
		min-width: 56px;
	}

	.mprog .fig {
		white-space: nowrap;
	}

	/* The Unlink cell: the row's only control, right-aligned, muted until
	   hovered (the relations panel's remove keeps the same voice). */
	.remove {
		text-align: right;
	}

	.remove :global(.btn) {
		color: var(--minerva-fg-muted);
	}

	.remove :global(.btn:hover) {
		color: var(--minerva-fg);
	}

	.more {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--minerva-space-2);
		margin-top: var(--minerva-space-4);
	}

	.more-error {
		margin: 0;
		font-size: 13.5px;
		color: var(--minerva-error-text);
	}

	@media (max-width: 899.98px) {
		.table-wrap {
			overflow-x: visible;
		}

		table,
		tbody,
		tr,
		td {
			display: block;
		}

		tr {
			border: var(--minerva-border-w) solid var(--minerva-border);
			border-radius: var(--minerva-radius);
			padding: 6px 4px;
			margin-bottom: 12px;
		}

		tbody tr:last-child {
			margin-bottom: 0;
		}

		td {
			display: flex;
			align-items: center;
			justify-content: space-between;
			flex-wrap: wrap;
			gap: 4px 12px;
			padding: 7px 12px;
			border-bottom: 0;
		}

		td::before {
			content: attr(data-label);
			font-size: 13px;
			color: var(--minerva-fg-muted);
			flex: 0 0 auto;
		}

		/* The Unlink cell needs no label — the button is its own label. */
		td.remove {
			justify-content: flex-end;
		}

		td.remove::before {
			content: none;
		}
	}
</style>
