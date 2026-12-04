<script lang="ts">
	import PageHeader from '#lib/components/ui/PageHeader.svelte';
	import Banner from '#lib/components/ui/Banner.svelte';
	import Field from '#lib/components/ui/Field.svelte';
	import Select from '#lib/components/ui/Select.svelte';
	import Button from '#lib/components/ui/Button.svelte';
	import PageSkeleton from '#lib/components/ui/PageSkeleton.svelte';
	import EmptyState from '#lib/components/states/EmptyState.svelte';
	import ErrorState from '#lib/components/states/ErrorState.svelte';
	import StatusMark from '#lib/components/ui/StatusMark.svelte';
	import HoldMark from '#lib/components/ui/HoldMark.svelte';
	import AddMilestonePanel from '#lib/components/milestones/AddMilestonePanel.svelte';
	import { apiRequest } from '#lib/api';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import type { Milestone, MilestonePage } from '#lib/server/api';
	import { STATUSES, statusLabel } from '#lib/status';
	import { fmtDate, personLabel } from '#lib/format';
	import { can } from '#lib/permissions';
	import type { PageProps } from './$types';

	// Roadmap 4.3 step 1: the read-only milestone list. Fetched in the browser
	// (the board / detail / admin pattern), filterable by search and effective
	// status, D16-paginated with "Show more". The list itself is identical for
	// every role; 4.7 adds the create path, gated on can(role, 'edit') — the
	// server still enforces the role.
	const PAGE_SIZE = 50;
	const SEARCH_CAP = 100;
	const DEBOUNCE_MS = 250;

	const STATUS_OPTIONS = [
		{ value: '', label: 'All statuses' },
		...STATUSES.map((s) => ({ value: s, label: statusLabel(s) }))
	];

	let items = $state<Milestone[]>([]);
	let total = $state(0);
	// Whether any page has landed yet: the very first load gets the skeleton,
	// later reloads only mark the results region busy so the search input —
	// outside the region — never loses focus.
	let loaded = $state(false);
	let loading = $state(true);
	let loadError = $state(false);
	let busy = $state(false);
	let regionError = $state(false);
	let moreBusy = $state(false);
	let moreError = $state<string | null>(null);
	let liveMsg = $state('');

	// One-shot notice handed over by the detail page after a delete (goto's
	// state option). Read at mount and dropped from history, so neither a
	// reload nor a later visit re-shows it.
	const flash: string | null =
		typeof (page.state as { milestoneFlash?: unknown }).milestoneFlash === 'string'
			? (page.state as { milestoneFlash: string }).milestoneFlash
			: null;
	if (flash !== null) history.replaceState({ ...history.state, milestoneFlash: undefined }, '');

	let rawQuery = $state('');
	let statusFilter = $state(''); // '' = All statuses
	const filtersActive = $derived(rawQuery.trim() !== '' || statusFilter !== '');

	// A plain counter (not $state): it only drops stale responses — the detail
	// page's generation-counter idea.
	let gen = 0;

	// One effect owns the initial load and every search/filter change. Its only
	// dependencies are the two filter states, so results swapping in never
	// re-trigger it (the Svelte 5 debounce lesson). The first run loads
	// immediately; later runs wait for the typing to pause.
	let firstRun = true;
	$effect(() => {
		const term = rawQuery.trim();
		const status = statusFilter;
		if (firstRun) {
			firstRun = false;
			void loadPage(term, status);
			return;
		}
		const timer = setTimeout(() => void loadPage(term, status), DEBOUNCE_MS);
		return () => clearTimeout(timer);
	});

	function queryUrl(term: string, status: string, offset: number): string {
		const params = new URLSearchParams({ limit: String(PAGE_SIZE), offset: String(offset) });
		if (status) params.set('status', status);
		if (term) params.set('q', term);
		return `/api/milestones?${params}`;
	}

	async function loadPage(term: string, status: string) {
		const g = ++gen;
		if (loaded) busy = true;
		else loading = true;
		regionError = false;
		loadError = false;
		moreBusy = false;
		moreError = null;
		const res = await apiRequest<MilestonePage>('GET', queryUrl(term, status, 0));
		if (g !== gen) return;
		loading = false;
		busy = false;
		if (res.ok) {
			items = res.data.items;
			total = res.data.total;
			loaded = true;
			liveMsg = `${total} milestone${total === 1 ? '' : 's'}`;
		} else if (loaded) {
			regionError = true;
		} else {
			loadError = true;
		}
	}

	async function showMore() {
		if (moreBusy || items.length >= total) return;
		// A filter change mid-append bumps the generation; this batch is then
		// stale and must not touch the new list.
		const g = gen;
		moreBusy = true;
		moreError = null;
		const res = await apiRequest<MilestonePage>(
			'GET',
			queryUrl(rawQuery.trim(), statusFilter, items.length)
		);
		moreBusy = false;
		if (g !== gen) return;
		if (res.ok) {
			// Rows can shift pages between requests, so append deduped by id
			// (the board's Show more rule) rather than trusting the offset.
			const seen = new Set(items.map((m) => m.id));
			for (const m of res.data.items) if (!seen.has(m.id)) items.push(m);
			total = res.data.total;
		} else {
			moreError = "Couldn't load more.";
		}
	}

	function retryLoad() {
		void loadPage(rawQuery.trim(), statusFilter);
	}

	function clearFilters() {
		rawQuery = '';
		statusFilter = '';
	}

	let { data }: PageProps = $props();
	const canEdit = $derived(can(data.user.role, 'edit'));
	let panelOpen = $state(false);
</script>

{#snippet addMilestone()}
	<Button variant="primary" onclick={() => (panelOpen = true)}>Add milestone</Button>
{/snippet}

{#if flash}
	<Banner dismissible>{flash}</Banner>
{/if}

<PageHeader
	title="Milestones"
	description="The steps that get each goal done."
	actions={canEdit ? addMilestone : undefined}
/>

<!-- Result counts announce here after every load. -->
<div class="vh" aria-live="polite">{liveMsg}</div>

{#if loading}
	<PageSkeleton />
{:else if loadError}
	<ErrorState level={2} title="Couldn't load milestones" onretry={retryLoad} />
{:else}
	<!-- The filter bar lives outside the results region: reloads swap the
	     region only, so the search input keeps focus and its value. -->
	<div class="filters">
		<div class="search-wrap">
			<Field
				id="milestone-search"
				label="Search milestones"
				bind:value={rawQuery}
				maxLength={SEARCH_CAP}
			/>
		</div>
		<Select bind:value={statusFilter} options={STATUS_OPTIONS} aria-label="Filter by status" />
	</div>

	<section class="results" aria-busy={busy} aria-label="Milestones">
		{#if regionError}
			<div class="region-error">
				<p>Couldn't load the milestones.</p>
				<Button variant="secondary" onclick={retryLoad}>Try again</Button>
			</div>
		{:else if items.length === 0 && !filtersActive}
			<EmptyState
				icon="milestone"
				title="No milestones yet."
				message={canEdit
					? 'Add your first milestone to get started.'
					: 'Milestones will appear here once someone creates one.'}
				actions={canEdit ? addMilestone : undefined}
			/>
		{:else if items.length === 0}
			<EmptyState
				icon="milestone"
				title="No milestones match."
				message="Try a different search or status."
			>
				{#snippet actions()}
					<Button variant="secondary" onclick={clearFilters}>Clear filters</Button>
				{/snippet}
			</EmptyState>
		{:else}
			<p class="count fig">{total} milestone{total === 1 ? '' : 's'}</p>
			<div class="table-card">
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
										<!-- The thermometer reads the real task counts; the
										     tint follows the effective status, the words carry
										     the numbers, so the bar stays aria-hidden. -->
										<div class="prog">
											<span
												class="fill fill--slim"
												data-status={m.status}
												style="--pct: {m.percent_complete}%"
												aria-hidden="true"
											>
												<span class="fill-bar"></span>
											</span>
											<span class="txt fig"
												>{m.task_counts.done} of {m.task_counts.total} tasks -
												{m.percent_complete}%</span
											>
										</div>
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
{/if}

{#if canEdit}
	<AddMilestonePanel bind:open={panelOpen} onCreated={(m) => goto(`/milestones/${m.id}`)} />
{/if}

<style>
	.filters {
		display: flex;
		align-items: flex-end;
		flex-wrap: wrap;
		gap: var(--minerva-space-4);
		margin-bottom: var(--minerva-space-5);
	}

	.search-wrap {
		flex: 1 1 220px;
		max-width: 360px;
	}

	.count {
		margin: 0 0 var(--minerva-space-3);
		font-size: 13px;
		color: var(--minerva-fg-muted);
	}

	.results {
		min-height: 120px;
	}

	.region-error {
		display: flex;
		align-items: center;
		gap: var(--minerva-space-3);
		flex-wrap: wrap;
		padding: var(--minerva-space-5);
		background: var(--minerva-surface);
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
	}

	.region-error p {
		margin: 0;
		font-size: 14.5px;
	}

	/* The admin-screen table pattern (People): semantic table with a visually
	   hidden header, stacking into labelled cards below the shell's 900px. */
	.table-card {
		background: var(--minerva-surface);
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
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
	   dashboard's manual-row treatment — a person set this status by hand. */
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

	.none {
		color: var(--minerva-fg-muted);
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
		.table-card {
			overflow-x: visible;
			padding: 12px;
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
