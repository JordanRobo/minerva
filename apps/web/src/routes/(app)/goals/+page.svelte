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
	import Avatar from '#lib/components/ui/Avatar.svelte';
	import AddGoalPanel from '#lib/components/goals/AddGoalPanel.svelte';
	import { apiRequest } from '#lib/api';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import type { Goal, GoalPage } from '#lib/server/api';
	import { STATUSES, statusLabel } from '#lib/status';
	import { fmtDate, personLabel } from '#lib/format';
	import { can } from '#lib/permissions';
	import type { PageProps } from './$types';

	// Roadmap 4.4 step 1: the read-only goals list, mirroring the milestones
	// list (4.3 step 1). Fetched in the browser, filterable by search and
	// effective status, D16-paginated with "Show more". The list itself is
	// identical for every role; 4.4 step 4 adds the create path, gated on
	// can(role, 'edit') — the server still enforces the role.
	const PAGE_SIZE = 50;
	const SEARCH_CAP = 100;
	const DEBOUNCE_MS = 250;

	const STATUS_OPTIONS = [
		{ value: '', label: 'All statuses' },
		...STATUSES.map((s) => ({ value: s, label: statusLabel(s) }))
	];

	let items = $state<Goal[]>([]);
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
	// reload nor a later visit re-shows it (the milestones list's mechanism).
	const flash: string | null =
		typeof (page.state as { goalFlash?: unknown }).goalFlash === 'string'
			? (page.state as { goalFlash: string }).goalFlash
			: null;
	if (flash !== null) history.replaceState({ ...history.state, goalFlash: undefined }, '');

	let rawQuery = $state('');
	let statusFilter = $state(''); // '' = All statuses
	const filtersActive = $derived(rawQuery.trim() !== '' || statusFilter !== '');

	// A plain counter (not $state): it only drops stale responses (the detail
	// page's generation-counter idea).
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
		return `/api/goals?${params}`;
	}

	async function loadPage(term: string, status: string) {
		const g = ++gen;
		if (loaded) busy = true;
		else loading = true;
		regionError = false;
		loadError = false;
		moreBusy = false;
		moreError = null;
		const res = await apiRequest<GoalPage>('GET', queryUrl(term, status, 0));
		if (g !== gen) return;
		loading = false;
		busy = false;
		if (res.ok) {
			items = res.data.items;
			total = res.data.total;
			loaded = true;
			liveMsg = `${total} goal${total === 1 ? '' : 's'}`;
			// A successful retry after a first-load failure lands here too:
			// clearing loadError above plus this swap is what ends the error
			// state (the 4.3 fix-forward rule).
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
		const res = await apiRequest<GoalPage>(
			'GET',
			queryUrl(rawQuery.trim(), statusFilter, items.length)
		);
		moreBusy = false;
		if (g !== gen) return;
		if (res.ok) {
			// Rows can shift pages between requests, so append deduped by id
			// (the board's Show more rule) rather than trusting the offset.
			const seen = new Set(items.map((g) => g.id));
			for (const g of res.data.items) if (!seen.has(g.id)) items.push(g);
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

{#snippet addGoal()}
	<Button variant="primary" onclick={() => (panelOpen = true)}>Add goal</Button>
{/snippet}

{#if flash}
	<Banner dismissible>{flash}</Banner>
{/if}

<PageHeader title="Goals" description="What we're working towards." actions={canEdit ? addGoal : undefined} />

<!-- Result counts announce here after every load. -->
<div class="vh" aria-live="polite">{liveMsg}</div>

{#if loading}
	<PageSkeleton />
{:else if loadError}
	<ErrorState level={2} title="Couldn't load goals" onretry={retryLoad} />
{:else}
	<!-- The filter bar lives outside the results region: reloads swap the
	     region only, so the search input keeps focus and its value. -->
	<div class="filters">
		<div class="search-wrap">
			<Field id="goal-search" label="Search goals" bind:value={rawQuery} maxLength={SEARCH_CAP} />
		</div>
		<Select bind:value={statusFilter} options={STATUS_OPTIONS} aria-label="Filter by status" />
	</div>

	<section class="results" aria-busy={busy} aria-label="Goals">
		{#if regionError}
			<div class="region-error">
				<p>Couldn't load the goals.</p>
				<Button variant="secondary" onclick={retryLoad}>Try again</Button>
			</div>
		{:else if items.length === 0 && !filtersActive}
			<EmptyState
				icon="goal"
				title="No goals yet."
				message={canEdit
					? 'Add your first goal to get started.'
					: 'Goals will appear here once someone adds one.'}
				actions={canEdit ? addGoal : undefined}
			/>
		{:else if items.length === 0}
			<EmptyState icon="goal" title="No goals match." message="Try a different search or status.">
				{#snippet actions()}
					<Button variant="secondary" onclick={clearFilters}>Clear filters</Button>
				{/snippet}
			</EmptyState>
		{:else}
			<p class="count fig">{total} goals</p>
			<div class="table-card">
				<table>
					<thead class="vh">
						<tr>
							<th scope="col">Goal</th>
							<th scope="col">Status</th>
							<th scope="col">Target date</th>
							<th scope="col">Owner</th>
							<th scope="col" class="c-miles">Milestones</th>
							<th scope="col">Progress</th>
						</tr>
					</thead>
					<tbody>
						{#each items as g (g.id)}
							<tr class:manual={g.status_source === 'manual'}>
								<td data-label="Goal">
									<span class="gname">
										{#if g.status_source === 'manual'}<HoldMark />{/if}
										<a href="/goals/{g.id}">{g.title}</a>
									</span>
								</td>
								<td data-label="Status">
									<span class="status-cell">
										<StatusMark status={g.status} />
										{#if g.status_source === 'manual'}
											<span class="computed fig">computed {statusLabel(g.automatic_status)}</span>
										{/if}
									</span>
								</td>
								<td data-label="Target date">
									{#if g.target_date}
										<span class="fig">{fmtDate(g.target_date)}</span>
									{:else}
										<span class="none">No target date</span>
									{/if}
								</td>
								<td data-label="Owner">
									{#if g.owner}
										<span class="owner-line"
											><Avatar name={g.owner.display_name} />{personLabel(g.owner)}</span
										>
									{:else}
										<span class="none">No owner</span>
									{/if}
								</td>
								<td class="c-miles" data-label="Milestones">
									<span class="fig">{g.milestone_count}</span>
								</td>
								<td class="c-prog" data-label="Progress">
									<!-- Roadmap 3.17: a goal's fill is the sum of its linked
									     milestones' task counts; a shared milestone counts in
									     full. Tinted by the effective status. -->
									<span
										class="mprog"
										><span
											class="fill fill--slim"
											style={`--pct:${g.percent_complete}%`}
											data-status={g.status}><span class="fill-bar"></span></span
										><span class="fig"
											>{g.task_counts.done} of {g.task_counts.total} -
											{g.percent_complete}%</span
										></span
									>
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
	<AddGoalPanel bind:open={panelOpen} onCreated={(g) => goto(`/goals/${g.id}`)} />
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
		font-weight: 500;
		line-height: 1;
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

	/* The admin-screen table pattern (People, milestones): semantic table with
	   a visually hidden header, stacking into labelled cards below 900px. */
	.table-card {
		background: var(--minerva-surface);
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
		box-shadow: var(--minerva-shadow-panel);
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
		height: 44px;
		border-bottom: var(--minerva-border-w) solid var(--minerva-border);
		vertical-align: middle;
	}

	tbody tr:last-child td {
		border-bottom: 0;
	}

	/* The hand-set hold (DESIGN.md): the manual wash token, the
	   milestones list's manual-row treatment — a person set this status by
	   hand. */
	tr.manual {
		background: var(--minerva-manual-wash);
	}

	.gname {
		display: inline-flex;
		align-items: center;
		gap: var(--minerva-space-2);
		font-weight: 500;
	}

	.gname a:hover {
		text-decoration: underline;
	}

	.status-cell {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 2px;
	}

	/* The "computed …" reference under a hand-set status — mono, slate, so it
	   reads as a derived figure rather than the headline. */
	.computed {
		font-size: 12px;
		font-weight: 500;
		color: var(--minerva-fg-muted);
		white-space: nowrap;
	}

	/* The reinstated Milestones count: a single tabular figure, centred. */
	.c-miles {
		text-align: center;
	}

	.c-miles .fig {
		display: inline-block;
	}

	/* The reinstated Progress column: a slim thermo beside the figures (the
	   base.css .fill system). */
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

	.owner-line {
		display: inline-flex;
		align-items: center;
		gap: 8px;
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
			box-shadow: var(--minerva-shadow-panel);
			padding: 14px;
			margin-bottom: var(--minerva-space-3);
		}

		tbody tr:last-child {
			margin-bottom: 0;
		}

		/* Card pattern (audit B8): 14px inset, 10px between rows, no fixed
		   row height — each field row is only as tall as its content. */
		td {
			display: flex;
			align-items: center;
			justify-content: space-between;
			flex-wrap: wrap;
			gap: 4px 12px;
			height: auto;
			padding: 0;
			margin-bottom: 10px;
			border-bottom: 0;
		}

		td:last-child {
			margin-bottom: 0;
		}

		.gname {
			font-size: 15px;
		}

		td::before {
			content: attr(data-label);
			font-size: 13px;
			color: var(--minerva-fg-muted);
			flex: 0 0 auto;
		}
	}
</style>
