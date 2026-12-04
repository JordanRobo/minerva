<script lang="ts">
	import Button from '../ui/Button.svelte';
	import FormAlert from '../ui/FormAlert.svelte';
	import Icon from '../icons/Icon.svelte';
	import { apiRequest } from '#lib/api';
	import type { Task, TaskPage } from '#lib/server/api';
	import { taskStatusLabel } from '#lib/task-status';
	import { fmtDate, personLabel } from '#lib/format';

	// Roadmap 4.3 step 2: the milestone detail page's linked-tasks panel. The
	// list is fetched separately from the milestone (the relations panel's
	// containment principle): a failed read shows an in-panel retry and never
	// fails the page. Read-only — no move/edit controls, no filters.
	const PAGE_SIZE = 50;

	let { milestoneId, ...rest }: { milestoneId: string } & Record<string, unknown> = $props();

	let items = $state<Task[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let failed = $state(false);
	let moreBusy = $state(false);
	let moreError = $state<string | null>(null);

	// A plain counter (the page's pattern): it drops stale list responses when
	// the milestone id changes mid-flight, so navigating between two milestones
	// never shows the other's tasks.
	let gen = 0;

	// Reset + reload keyed on the milestone id alone — reading the list state
	// here would re-run the effect on every append and wipe the panel.
	$effect(() => {
		items = [];
		moreBusy = false;
		moreError = null;
		load(milestoneId);
	});

	async function load(id: string) {
		const g = ++gen;
		loading = true;
		failed = false;
		const res = await apiRequest<TaskPage>(
			'GET',
			`/api/tasks?milestone_id=${encodeURIComponent(id)}&limit=${PAGE_SIZE}&offset=0`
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
		const res = await apiRequest<TaskPage>(
			'GET',
			`/api/tasks?milestone_id=${encodeURIComponent(milestoneId)}&limit=${PAGE_SIZE}&offset=${items.length}`
		);
		moreBusy = false;
		if (g !== gen) return;
		if (res.ok) {
			// Rows can shift pages between requests, so append deduped by id
			// (the list's Show more rule).
			const seen = new Set(items.map((t) => t.id));
			for (const t of res.data.items) if (!seen.has(t.id)) items.push(t);
			total = res.data.total;
		} else {
			moreError = "Couldn't load more.";
		}
	}
</script>

<section class="panel" aria-labelledby="linked-tasks-heading" {...rest}>
	<h2 id="linked-tasks-heading">
		Tasks
		{#if !loading && !failed}<span class="count fig">{total}</span>{/if}
	</h2>

	{#if loading}
		<p class="panel-note" role="status">Loading tasks…</p>
	{:else if failed}
		<div class="panel-error">
			<FormAlert>Couldn't load the tasks.</FormAlert>
			<Button variant="secondary" onclick={() => load(milestoneId)}>Try again</Button>
		</div>
	{:else if items.length === 0}
		<p class="none">No tasks in this milestone yet.</p>
	{:else}
		<ul class="task-list">
			{#each items as t (t.id)}
				<li class="task-row">
					<a class="task-link" href="/tasks/{t.id}">{t.title}</a>
					<span class="task-status">{taskStatusLabel(t.status)}</span>
					{#if t.target_date}
						<span class="task-due fig">{fmtDate(t.target_date)}</span>
					{:else}
						<span class="task-due none">No due date</span>
					{/if}
					{#if t.assignee}
						<span class="task-assignee">{personLabel(t.assignee)}</span>
					{/if}
					{#if t.is_blocked && t.status !== 'done'}
						<!-- Neutral on purpose: icon plus text, no status hue (4.1). -->
						<span class="badge"><Icon name="lock" size={12} />Blocked</span>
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
	/* The detail page's panel chrome, kept consistent with Details,
	   Description and the task detail panels (tokens only). */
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

	.task-list {
		list-style: none;
		margin: var(--minerva-space-3) 0 0;
		padding: 0;
		display: grid;
		gap: var(--minerva-space-2);
	}

	.task-row {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 2px 10px;
		min-width: 0;
	}

	/* Underlined even at rest: inside a panel this is a link in running text,
	   not a card title, and the underline is what says so (the relations
	   panel's treatment). */
	.task-link {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		text-decoration: underline;
		text-decoration-color: color-mix(in oklch, var(--minerva-fg) 40%, transparent);
		text-underline-offset: 3px;
		font-size: 14.5px;
	}

	.task-link:hover {
		text-decoration-color: var(--minerva-fg);
	}

	.task-status,
	.task-due,
	.task-assignee {
		font-size: 13px;
		color: var(--minerva-fg-muted);
		white-space: nowrap;
	}

	/* Neutral on purpose: icon plus text, no status hue (4.1). */
	.badge {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: 12.5px;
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
