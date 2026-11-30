<script lang="ts">
	import PageHeader from '$lib/components/ui/PageHeader.svelte';
	import Button from '$lib/components/ui/Button.svelte';
	import Icon from '$lib/components/icons/Icon.svelte';
	import PageSkeleton from '$lib/components/ui/PageSkeleton.svelte';
	import ErrorState from '$lib/components/states/ErrorState.svelte';
	import { apiRequest } from '$lib/api';
	import type { Milestone, Task } from '$lib/server/api';
	import { taskStatusLabel } from '$lib/task-status';
	import type { PageProps } from './$types';

	// Roadmap 4.2 step 1: the read-only task detail page. Like the board and
	// the admin screens, the data is fetched in the BROWSER on mount through
	// apiRequest (not a server load), so rate limiting keys on the client IP
	// and the browser owns the session cookie.
	let { params }: PageProps = $props();

	let loading = $state(true);
	let notFound = $state(false);
	let loadError = $state(false);
	let task = $state<Task | null>(null);
	// The linked milestone's title, resolved after the task loads. Null means
	// "not known" and renders as the neutral fallback — a failed read must not
	// fail the page.
	let milestoneTitle = $state<string | null>(null);

	// A plain counter (not $state): it only drops stale responses when the id
	// changes mid-flight (the board's generation-counter idea).
	let gen = 0;

	// Runs on mount and again whenever the id changes, so navigating between
	// two tasks never shows the other one's content.
	$effect(() => {
		load(params.id);
	});

	async function load(id: string) {
		const g = ++gen;
		loading = true;
		notFound = false;
		loadError = false;
		task = null;
		milestoneTitle = null;

		const res = await apiRequest<Task>('GET', `/api/tasks/${id}`);
		if (g !== gen) return;

		if (res.ok) {
			task = res.data;
			loading = false;
			if (task.milestone_id) loadMilestone(task.milestone_id, g);
		} else if (res.status === 404 || res.status === 400) {
			// A malformed id is a 400 from the path decoder; both read as "no
			// such task" — never show raw codes.
			notFound = true;
			loading = false;
		} else {
			loadError = true;
			loading = false;
		}
	}

	async function loadMilestone(id: string, g: number) {
		const res = await apiRequest<Milestone>('GET', `/api/milestones/${id}`);
		if (g !== gen) return;
		if (res.ok) milestoneTitle = res.data.title;
		// A failure keeps the neutral fallback — it must not fail the page.
	}

	function fmtDate(iso: string): string {
		return new Date(`${iso}T00:00:00`).toLocaleDateString('en-GB', {
			day: '2-digit',
			month: 'short',
			year: 'numeric'
		});
	}

	function fmtStamp(iso: string): string {
		return new Date(iso).toLocaleString('en-GB', {
			day: '2-digit',
			month: 'short',
			year: 'numeric',
			hour: '2-digit',
			minute: '2-digit'
		});
	}
</script>

{#snippet backToTasks()}
	<Button variant="ghost" href="/tasks">← Tasks</Button>
{/snippet}

<PageHeader title={task ? task.title : 'Task'} secondary={backToTasks} />

{#if loading}
	<PageSkeleton />
{:else if notFound}
	<ErrorState
		level={2}
		title="Task not found"
		message="That task doesn't exist any more."
		actions={backToTasks}
	/>
{:else if loadError}
	<ErrorState level={2} title="Couldn't load this task" onretry={() => load(params.id)} />
{:else if task}
	<!-- DOM order is the mobile layout (details above description); at 900px
	     grid-template-areas swaps them into two columns. -->
	<div class="detail">
		<aside class="panel details" aria-labelledby="task-details-heading">
			<h2 id="task-details-heading">Details</h2>
			<dl>
				<div class="row">
					<dt>Status</dt>
					<dd>{taskStatusLabel(task.status)}</dd>
				</div>
				<div class="row">
					<dt>Assignee</dt>
					{#if task.assignee}
						<dd>{task.assignee.display_name}{task.assignee.active ? '' : ' (deactivated)'}</dd>
					{:else}
						<dd class="none">Unassigned</dd>
					{/if}
				</div>
				<div class="row">
					<dt>Milestone</dt>
					{#if task.milestone_id}
						<dd>{milestoneTitle ?? 'Linked milestone'}</dd>
					{:else}
						<dd class="none">No milestone</dd>
					{/if}
				</div>
				<div class="row">
					<dt>Due date</dt>
					{#if task.target_date}
						<dd class="fig">{fmtDate(task.target_date)}</dd>
					{:else}
						<dd class="none">No due date</dd>
					{/if}
				</div>
				{#if task.is_blocked && task.status !== 'done'}
					<!-- Neutral on purpose: icon plus text, no status hue (4.1). -->
					<div class="row">
						<dt>Blocked</dt>
						<dd><span class="badge"><Icon name="lock" size={12} />Blocked</span></dd>
					</div>
				{/if}
				<div class="row">
					<dt>Created</dt>
					<dd class="fig">{fmtStamp(task.created_at)}</dd>
				</div>
				<div class="row">
					<dt>Updated</dt>
					<dd class="fig">{fmtStamp(task.updated_at)}</dd>
				</div>
			</dl>
		</aside>

		<section class="panel description-panel" aria-labelledby="task-description-heading">
			<h2 id="task-description-heading">Description</h2>
			{#if task.description}
				<!-- Plain text with line breaks kept; Svelte escapes it, so it is
				     never rendered as HTML. -->
				<p class="description">{task.description}</p>
			{:else}
				<p class="none">No description</p>
			{/if}
		</section>
	</div>
{/if}

<style>
	.detail {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: var(--minerva-space-4);
		align-items: start;
	}

	@media (min-width: 900px) {
		/* Description takes the main column; details is a fixed-width side
		   panel. minmax(0, …) keeps long text from widening the grid past the
		   viewport (the board's min-width: 0 lesson). */
		.detail {
			grid-template-columns: minmax(0, 1fr) 320px;
			grid-template-areas: 'description details';
		}

		.description-panel {
			grid-area: description;
		}

		.details {
			grid-area: details;
		}
	}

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

	.description-panel p {
		margin: var(--minerva-space-3) 0 0;
	}

	/* Line breaks kept, long lines wrapped — plain text only. */
	.description {
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}

	.none {
		color: var(--minerva-fg-muted);
	}

	dl {
		margin: var(--minerva-space-3) 0 0;
		display: grid;
		gap: var(--minerva-space-3);
	}

	/* Small-caps slate terms, per the design system's label style. */
	.row dt {
		font-size: 11px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--minerva-fg-muted);
	}

	.row dd {
		margin: 2px 0 0;
		font-size: 14.5px;
	}

	/* Neutral on purpose: icon plus text, no status hue (4.1). */
	.badge {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: 12.5px;
		color: var(--minerva-fg-muted);
	}
</style>
