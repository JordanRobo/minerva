<script lang="ts">
	import Button from '../ui/Button.svelte';
	import FormAlert from '../ui/FormAlert.svelte';
	import StatusMark from '../ui/StatusMark.svelte';
	import HoldMark from '../ui/HoldMark.svelte';
	import { apiRequest } from '$lib/api';
	import type { Goal, GoalPage } from '$lib/server/api';
	import { statusLabel } from '$lib/status';
	import { personLabel } from '$lib/format';

	// Roadmap 4.3 step 2: the milestone detail page's linked-goals panel — the
	// same containment pattern as the linked-tasks panel (its own fetch, its
	// own states; a failed read never fails the page). Goal titles are PLAIN
	// TEXT, not links: the goal pages land with roadmap 4.4, which will turn
	// each title into one.
	const PAGE_SIZE = 50;

	let {
		milestoneId,
		refreshNonce = 0,
		...rest
	}: { milestoneId: string; refreshNonce?: number } & Record<string, unknown> = $props();

	let items = $state<Goal[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let failed = $state(false);
	let moreBusy = $state(false);
	let moreError = $state<string | null>(null);

	// A plain counter: it drops stale list responses when the milestone id
	// changes mid-flight (the page's pattern).
	let gen = 0;

	// Reset + reload keyed on the milestone id alone (the RelationPanel lesson).
	$effect(() => {
		items = [];
		moreBusy = false;
		moreError = null;
		load(milestoneId);
	});

	// Silent refetch (roadmap 4.7 step 2): after a milestone save re-reads the
	// rollup without the loading flash; rows stay on screen and a failure
	// keeps them (the save itself worked — stale beats gone). The gen counter
	// drops it if a reset or another fetch overtook it.
	async function load(id: string, silent = false) {
		const g = ++gen;
		if (!silent) {
			loading = true;
			failed = false;
		}
		const res = await apiRequest<GoalPage>(
			'GET',
			`/api/milestones/${encodeURIComponent(id)}/goals?limit=${PAGE_SIZE}&offset=0`
		);
		if (g !== gen) return;
		loading = false;
		if (res.ok) {
			items = res.data.items;
			total = res.data.total;
		} else if (!silent) {
			items = [];
			failed = true;
		}
	}

	// The nonce effect compares against a plain seen value (the CommentPanel
	// discardNonce pattern): the reset effect above keys on milestoneId alone,
	// so a nonce bump refetches without re-running the id reset.
	let seenNonce = 0;
	$effect(() => {
		const n = refreshNonce;
		if (n === seenNonce) return;
		seenNonce = n;
		load(milestoneId, true);
	});

	async function showMore() {
		if (moreBusy || items.length >= total) return;
		const g = gen;
		moreBusy = true;
		moreError = null;
		const res = await apiRequest<GoalPage>(
			'GET',
			`/api/milestones/${encodeURIComponent(milestoneId)}/goals?limit=${PAGE_SIZE}&offset=${items.length}`
		);
		moreBusy = false;
		if (g !== gen) return;
		if (res.ok) {
			const seen = new Set(items.map((g) => g.id));
			for (const g of res.data.items) if (!seen.has(g.id)) items.push(g);
			total = res.data.total;
		} else {
			moreError = "Couldn't load more.";
		}
	}
</script>

<section class="panel" aria-labelledby="linked-goals-heading" {...rest}>
	<h2 id="linked-goals-heading">
		Goals
		{#if !loading && !failed}<span class="count fig">{total}</span>{/if}
	</h2>

	{#if loading}
		<p class="panel-note" role="status">Loading goals…</p>
	{:else if failed}
		<div class="panel-error">
			<FormAlert>Couldn't load the goals.</FormAlert>
			<Button variant="secondary" onclick={() => load(milestoneId)}>Try again</Button>
		</div>
	{:else if items.length === 0}
		<p class="none">Not linked to any goal yet.</p>
	{:else}
		<ul class="goal-list">
			{#each items as g (g.id)}
				<li class="goal-row">
					<span class="goal-title">
						{#if g.status_source === 'manual'}<HoldMark />{/if}
						{g.title}
					</span>
					<span class="goal-status">
						<StatusMark status={g.status} />
						{#if g.status_source === 'manual'}
							<span class="computed fig">computed {statusLabel(g.automatic_status)}</span>
						{/if}
					</span>
					{#if g.owner}
						<span class="goal-owner">{personLabel(g.owner)}</span>
					{/if}
				</li>
			{/each}
		</ul>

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

	.goal-list {
		list-style: none;
		margin: var(--minerva-space-3) 0 0;
		padding: 0;
		display: grid;
		gap: var(--minerva-space-3);
	}

	.goal-row {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 2px 10px;
		min-width: 0;
	}

	/* Plain text on purpose: the goal pages arrive with roadmap 4.4. */
	.goal-title {
		display: inline-flex;
		align-items: center;
		gap: var(--minerva-space-2);
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: 14.5px;
		font-weight: 500;
	}

	.goal-status {
		display: inline-flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 2px 8px;
	}

	.computed {
		font-size: 11.5px;
		color: var(--minerva-fg-muted);
		white-space: nowrap;
	}

	.goal-owner {
		font-size: 13px;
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
</style>
