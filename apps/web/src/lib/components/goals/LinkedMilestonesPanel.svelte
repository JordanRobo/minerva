<script lang="ts">
	import Button from '../ui/Button.svelte';
	import FormAlert from '../ui/FormAlert.svelte';
	import StatusMark from '../ui/StatusMark.svelte';
	import HoldMark from '../ui/HoldMark.svelte';
	import { apiRequest } from '$lib/api';
	import type { Milestone, MilestonePage } from '$lib/server/api';
	import { statusLabel } from '$lib/status';
	import { fmtDate, personLabel } from '$lib/format';

	// Roadmap 4.4 step 2: the goal detail page's linked-milestones panel — the
	// same containment pattern as the milestone detail's panels (its own fetch,
	// its own states; a failed read never fails the page). Rows reuse the
	// milestones list's table pattern: hidden headers, manual rows tinted,
	// stacking into labelled cards below 900px. Progress is figures only.
	const PAGE_SIZE = 50;

	let { goalId, ...rest }: { goalId: string } & Record<string, unknown> = $props();

	let items = $state<Milestone[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let failed = $state(false);
	let moreBusy = $state(false);
	let moreError = $state<string | null>(null);

	// A plain counter: it drops stale list responses when the goal id changes
	// mid-flight (the page's pattern).
	let gen = 0;

	// Reset + reload keyed on the goal id alone (the RelationPanel lesson).
	$effect(() => {
		items = [];
		moreBusy = false;
		moreError = null;
		load(goalId);
	});

	async function load(id: string) {
		const g = ++gen;
		loading = true;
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
</script>

<section class="panel" aria-labelledby="linked-milestones-heading" {...rest}>
	<h2 id="linked-milestones-heading">
		Milestones
		{#if !loading && !failed}<span class="count fig">{total}</span>{/if}
	</h2>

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
									<span class="fig"
										>{m.task_counts.done} of {m.task_counts.total} tasks -
										{m.percent_complete}%</span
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
</section>

<style>
	.panel {
		min-width: 0;
		background: var(--minerva-surface);
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
		box-shadow: 0 1px 3px color-mix(in oklch, var(--minerva-fg) 6%, transparent);
		padding: var(--minerva-space-5);
	}

	.panel h2 {
		margin: 0;
		font-size: 17px;
	}

	.count {
		color: var(--minerva-fg-muted);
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
		padding: 14px 16px;
		border-bottom: var(--minerva-border-w) solid var(--minerva-border);
		vertical-align: top;
	}

	tbody tr:last-child td {
		border-bottom: 0;
	}

	/* The hand-set hold (DESIGN.md): 13% pen-blue over the panel, the
	   milestones list's manual-row treatment — a person set this status by
	   hand. */
	tr.manual {
		background: color-mix(in oklch, var(--minerva-manual) 13%, transparent);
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

	.computed {
		font-size: 11.5px;
		color: var(--minerva-fg-muted);
		white-space: nowrap;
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
	}
</style>
