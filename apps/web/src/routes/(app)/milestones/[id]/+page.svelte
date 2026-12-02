<script lang="ts">
	import PageHeader from '$lib/components/ui/PageHeader.svelte';
	import Button from '$lib/components/ui/Button.svelte';
	import PageSkeleton from '$lib/components/ui/PageSkeleton.svelte';
	import ErrorState from '$lib/components/states/ErrorState.svelte';
	import StatusMark from '$lib/components/ui/StatusMark.svelte';
	import HoldMark from '$lib/components/ui/HoldMark.svelte';
	import LinkedTasksPanel from '$lib/components/milestones/LinkedTasksPanel.svelte';
	import LinkedGoalsPanel from '$lib/components/milestones/LinkedGoalsPanel.svelte';
	import { apiRequest } from '$lib/api';
	import type { Milestone } from '$lib/server/api';
	import { statusLabel } from '$lib/status';
	import { fmtDate, fmtStamp, personLabel } from '$lib/format';
	import type { PageProps } from './$types';

	// Roadmap 4.3 step 2: the read-only milestone detail page. Fetched in the
	// browser (the task detail's pattern) with a generation counter so
	// navigating between two milestones never shows the other's content. The
	// linked tasks and goals live in their own panels with their own fetches,
	// so a failed panel read never fails the page. Identical for every role —
	// no can(), nothing to gate.
	let { params }: PageProps = $props();

	let loading = $state(true);
	let notFound = $state(false);
	let loadError = $state(false);
	let milestone = $state<Milestone | null>(null);

	// A plain counter (not $state): it only drops stale responses when the id
	// changes mid-flight (the task detail's generation-counter idea).
	let gen = 0;

	$effect(() => {
		load(params.id);
	});

	async function load(id: string) {
		const g = ++gen;
		loading = true;
		notFound = false;
		loadError = false;
		milestone = null;

		const res = await apiRequest<Milestone>('GET', `/api/milestones/${id}`);
		if (g !== gen) return;

		if (res.ok) {
			milestone = res.data;
			loading = false;
		} else if (res.status === 404 || res.status === 400) {
			// A malformed id is a 400 from the path decoder; both read as "no
			// such milestone" — never show raw codes.
			notFound = true;
			loading = false;
		} else {
			loadError = true;
			loading = false;
		}
	}
</script>

{#snippet backToMilestones()}
	<Button variant="ghost" href="/milestones">← Milestones</Button>
{/snippet}

<PageHeader title={milestone ? milestone.title : 'Milestone'} secondary={backToMilestones} />

{#if loading}
	<PageSkeleton />
{:else if notFound}
	<ErrorState
		level={2}
		title="Milestone not found"
		message="That milestone doesn't exist any more."
		actions={backToMilestones}
	/>
{:else if loadError}
	<ErrorState level={2} title="Couldn't load this milestone" onretry={() => load(params.id)} />
{:else if milestone}
	<!-- DOM order is the mobile layout (details above everything); at 900px
	     grid-template-areas swaps them into two columns (the task detail's
	     shape: main column + fixed 320px details). -->
	<div class="detail">
		<aside class="panel details" aria-labelledby="milestone-details-heading">
			<h2 id="milestone-details-heading">Details</h2>
			<dl>
				<div class="row" class:manual={milestone.status_source === 'manual'}>
					<dt>Status</dt>
					<dd>
						<span class="status-line">
							<StatusMark status={milestone.status} />
							{#if milestone.status_source === 'manual'}<HoldMark />{/if}
						</span>
						{#if milestone.status_source === 'manual'}
							<p class="hold-sentence">
								Set by hand. The computed status is {statusLabel(milestone.automatic_status)}.
							</p>
						{/if}
					</dd>
				</div>
				<div class="row">
					<dt>Progress</dt>
					<dd>
						{#if milestone.task_counts.total === 0}
							<span class="none">No tasks yet</span>
						{:else}
							<!-- The row thermometer: real counts drive the fill,
							     tinted by effective status; the words carry the numbers. -->
							<div class="prog">
								<span
									class="fill fill--slim"
									data-status={milestone.status}
									style="--pct: {milestone.percent_complete}%"
									aria-hidden="true"
								>
									<span class="fill-bar"></span>
								</span>
								<span class="txt fig"
									>{milestone.task_counts.done} of {milestone.task_counts.total}
									tasks done - {milestone.percent_complete}%</span
								>
							</div>
						{/if}
					</dd>
				</div>
				<div class="row">
					<dt>Target date</dt>
					<dd>
						{#if milestone.target_date}
							<span class="fig">{fmtDate(milestone.target_date)}</span>
						{:else}
							<span class="none">No target date</span>
						{/if}
					</dd>
				</div>
				<div class="row">
					<dt>Owner</dt>
					<dd>
						{#if milestone.owner}
							{personLabel(milestone.owner)}
						{:else}
							<span class="none">No owner</span>
						{/if}
					</dd>
				</div>
				<div class="row">
					<dt>Created</dt>
					<dd class="fig">{fmtStamp(milestone.created_at)}</dd>
				</div>
				<div class="row">
					<dt>Updated</dt>
					<dd class="fig">{fmtStamp(milestone.updated_at)}</dd>
				</div>
			</dl>
		</aside>

		<section class="panel description-panel" aria-labelledby="milestone-description-heading">
			<h2 id="milestone-description-heading">Description</h2>
			{#if milestone.description}
				<!-- Plain text with line breaks kept; Svelte escapes it, so it is
				     never rendered as HTML. -->
				<p class="description">{milestone.description}</p>
			{:else}
				<p class="none">No description</p>
			{/if}
		</section>

		<div class="linked-tasks">
			<LinkedTasksPanel milestoneId={milestone.id} />
		</div>

		<div class="linked-goals">
			<LinkedGoalsPanel milestoneId={milestone.id} />
		</div>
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
		/* Description + panels take the main column; details is a fixed-width
		   side panel. minmax(0, …) keeps long text from widening the grid past
		   the viewport (the board's min-width: 0 lesson). */
		.detail {
			grid-template-columns: minmax(0, 1fr) 320px;
			grid-template-areas:
				'description details'
				'tasks details'
				'goals details';
		}

		.description-panel {
			grid-area: description;
		}

		.linked-tasks {
			grid-area: tasks;
		}

		.linked-goals {
			grid-area: goals;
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
		min-width: 0;
	}

	/* The hand-set hold (DESIGN.md): the list's 13% pen-blue over the row that
	   carries it — a person set this status by hand. */
	.row.manual {
		background: color-mix(in oklch, var(--minerva-manual) 13%, transparent);
		border-radius: var(--minerva-radius);
		padding: 10px 12px;
	}

	.status-line {
		display: inline-flex;
		align-items: center;
		gap: var(--minerva-space-3);
	}

	.hold-sentence {
		margin: 6px 0 0;
		font-size: 13.5px;
		color: var(--minerva-fg-muted);
	}
</style>
