<script lang="ts">
	import PageHeader from '$lib/components/ui/PageHeader.svelte';
	import Button from '$lib/components/ui/Button.svelte';
	import PageSkeleton from '$lib/components/ui/PageSkeleton.svelte';
	import ErrorState from '$lib/components/states/ErrorState.svelte';
	import StatusMark from '$lib/components/ui/StatusMark.svelte';
	import HoldMark from '$lib/components/ui/HoldMark.svelte';
	import StatusOverrideControl from '$lib/components/ui/StatusOverrideControl.svelte';
	import LinkedMilestonesPanel from '$lib/components/goals/LinkedMilestonesPanel.svelte';
	import { apiRequest } from '$lib/api';
	import type { Goal } from '$lib/server/api';
	import { statusLabel } from '$lib/status';
	import { fmtDate, fmtStamp, personLabel } from '$lib/format';
	import { can } from '$lib/permissions';
	import type { PageProps } from './$types';

	// Roadmap 4.4 step 2: the goal detail page, identical for every signed-in
	// role; step 3 adds the shared status-override control for edit roles,
	// sitting beneath the Status display (the page keeps rendering that display
	// from its own state). Browser fetch with a generation counter; panels fail
	// only inside themselves. There is no progress row (D21 — goals carry no
	// percentage) and no owner picker, edit or link/unlink UI (step 4).
	let { data, params }: PageProps = $props();
	const canEdit = $derived(can(data.user.role, 'edit'));

	let loading = $state(true);
	let notFound = $state(false);
	let loadError = $state(false);
	let goal = $state<Goal | null>(null);

	// A plain counter (not $state): it only drops stale responses when the id
	// changes mid-flight (the task/milestone detail's generation-counter idea).
	let gen = 0;

	$effect(() => {
		load(params.id);
	});

	async function load(id: string) {
		const g = ++gen;
		loading = true;
		notFound = false;
		loadError = false;
		goal = null;

		const res = await apiRequest<Goal>('GET', `/api/goals/${id}`);
		if (g !== gen) return;

		if (res.ok) {
			goal = res.data;
			loading = false;
		} else if (res.status === 404 || res.status === 400) {
			// A malformed id is a 400 from the path decoder; both read as "no
			// such goal" — never show raw codes.
			notFound = true;
			loading = false;
		} else {
			loadError = true;
			loading = false;
		}
	}
</script>

{#snippet backToGoals()}
	<Button variant="ghost" href="/goals">← Goals</Button>
{/snippet}

<PageHeader title={goal ? goal.title : 'Goal'} secondary={backToGoals} />

{#if loading}
	<PageSkeleton />
{:else if notFound}
	<ErrorState
		level={2}
		title="Goal not found"
		message="That goal doesn't exist any more."
		actions={backToGoals}
	/>
{:else if loadError}
	<!-- A successful retry replaces the goal and clears loadError above (the
	     4.3 fix-forward rule). -->
	<ErrorState level={2} title="Couldn't load this goal" onretry={() => load(params.id)} />
{:else if goal}
	<!-- DOM order is the mobile layout (details above everything); at 900px
	     grid-template-areas swaps them into two columns (the milestone detail's
	     shape: main column + fixed 320px details). -->
	<div class="detail">
		<aside class="panel details" aria-labelledby="goal-details-heading">
			<h2 id="goal-details-heading">Details</h2>
			<dl>
				<div class="row" class:manual={goal.status_source === 'manual'}>
					<dt>Status</dt>
					<dd>
						<span class="status-line">
							<StatusMark status={goal.status} />
							{#if goal.status_source === 'manual'}<HoldMark />{/if}
						</span>
						{#if goal.status_source === 'manual'}
							<p class="hold-sentence">
								Set by hand. The computed status is {statusLabel(goal.automatic_status)}.
							</p>
						{/if}
						{#if canEdit}
							<StatusOverrideControl
								kind="goal"
								id={goal.id}
								status={goal.status}
								statusSource={goal.status_source}
								automaticStatus={goal.automatic_status}
								title={goal.title}
								onchange={(g) => (goal = g as Goal)}
								onmissing={() => {
									goal = null;
									notFound = true;
								}}
							/>
						{/if}
					</dd>
				</div>
				<div class="row">
					<dt>Target date</dt>
					<dd>
						{#if goal.target_date}
							<span class="fig">{fmtDate(goal.target_date)}</span>
						{:else}
							<span class="none">No target date</span>
						{/if}
					</dd>
				</div>
				<div class="row">
					<dt>Owner</dt>
					<dd>
						{#if goal.owner}
							{personLabel(goal.owner)}
						{:else}
							<span class="none">No owner</span>
						{/if}
					</dd>
				</div>
				<div class="row">
					<dt>Created</dt>
					<dd class="fig">{fmtStamp(goal.created_at)}</dd>
				</div>
				<div class="row">
					<dt>Updated</dt>
					<dd class="fig">{fmtStamp(goal.updated_at)}</dd>
				</div>
			</dl>
		</aside>

		<section class="panel description-panel" aria-labelledby="goal-description-heading">
			<h2 id="goal-description-heading">Description</h2>
			{#if goal.description}
				<!-- Plain text with line breaks kept; Svelte escapes it, so it is
				     never rendered as HTML. -->
				<p class="description">{goal.description}</p>
			{:else}
				<p class="none">No description</p>
			{/if}
		</section>

		<div class="linked-milestones">
			<LinkedMilestonesPanel goalId={goal.id} />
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
		/* Description + linked milestones take the main column; details is a
		   fixed-width side panel. minmax(0, …) keeps long text from widening
		   the grid past the viewport (the board's min-width: 0 lesson). */
		.detail {
			grid-template-columns: minmax(0, 1fr) 320px;
			grid-template-areas:
				'description details'
				'milestones details';
		}

		.description-panel {
			grid-area: description;
		}

		.linked-milestones {
			grid-area: milestones;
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

	/* The hand-set hold (DESIGN.md): the list's 13% pen-blue over the row
	   that carries it — a person set this status by hand. */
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
