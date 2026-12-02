<script lang="ts">
	import { onMount } from 'svelte';
	import PageHeader from '$lib/components/ui/PageHeader.svelte';
	import EmptyState from '$lib/components/states/EmptyState.svelte';
	import ErrorState from '$lib/components/states/ErrorState.svelte';
	import PageSkeleton from '$lib/components/ui/PageSkeleton.svelte';
	import HoldMark from '$lib/components/ui/HoldMark.svelte';
	import { apiRequest } from '$lib/api';

	// Wire shapes of GET /api/dashboard/summary (roadmap 3.15, D22).
	type StatusKey = 'on_track' | 'at_risk' | 'off_track' | 'complete';

	interface StatusCount {
		count: number;
		manual: number;
	}
	interface KindSummary {
		total: number;
		manual: number;
		by_status: Record<StatusKey, StatusCount>;
	}
	interface ManuallySetItem {
		kind: 'goal' | 'milestone';
		id: string;
		title: string;
		status: StatusKey;
		automatic_status: StatusKey;
		target_date: string | null;
	}
	interface DashboardSummary {
		as_of: string;
		goals: KindSummary;
		milestones: KindSummary;
		manually_set: ManuallySetItem[];
	}
	// GET /api/dashboard/timeline (D22) — only what the headline distance bar
	// reads. Milestones carry a real percent_complete; goals fill by elapsed
	// share of their start→target window.
	interface TimelineItem {
		id: string;
		title: string;
		start_date: string | null;
		target_date: string | null;
		status: StatusKey;
		percent_complete?: number;
	}
	interface DashboardTimeline {
		goals: TimelineItem[];
		milestones: TimelineItem[];
	}

	const STATUS_ORDER: StatusKey[] = ['on_track', 'at_risk', 'off_track', 'complete'];
	const STATUS_LABEL: Record<StatusKey, string> = {
		on_track: 'On Track',
		at_risk: 'At Risk',
		off_track: 'Off Track',
		complete: 'Complete'
	};

	let summary = $state<DashboardSummary | null>(null);
	let timeline = $state<DashboardTimeline | null>(null);
	let failed = $state(false);

	async function load() {
		failed = false;
		const [res, tl] = await Promise.all([
			apiRequest<DashboardSummary>('GET', '/api/dashboard/summary'),
			apiRequest<DashboardTimeline>('GET', '/api/dashboard/timeline')
		]);
		if (res.ok) summary = res.data;
		else failed = true;
		// A failed timeline read only costs the headline bar, never the page.
		timeline = tl.ok ? tl.data : null;
	}

	// The headline distance: the soonest dated, unsettled goal climbs toward its
	// date (falling back to a milestone, whose percent is real task progress);
	// completed work is settled, not climbing, so it never headlines.
	const headline = $derived(
		(() => {
			if (!timeline) return null;
			const pick = (items: TimelineItem[]) =>
				items
					.filter((i) => i.target_date && i.status !== 'complete')
					.sort((a, b) => (a.target_date! < b.target_date! ? -1 : 1))[0] ?? null;
			return pick(timeline.goals) ?? pick(timeline.milestones);
		})()
	);

	function headlinePct(item: TimelineItem): number {
		if (item.percent_complete !== undefined) return item.percent_complete;
		if (!item.target_date) return 0;
		const target = Date.parse(`${item.target_date}T00:00:00Z`);
		if (!item.start_date) return 0;
		const start = Date.parse(`${item.start_date}T00:00:00Z`);
		if (target <= start) return 100;
		return Math.min(100, Math.max(0, Math.round(((Date.now() - start) / (target - start)) * 100)));
	}

	onMount(load);

	const kindRows = $derived(
		summary
			? [
					{ label: 'Goals', data: summary.goals },
					{ label: 'Milestones', data: summary.milestones }
				]
			: []
	);

	// The Big Read: each entity type is one thermometer, segmented by the real
	// status counts. Width is a true share of that type's total.
	function segments(kind: KindSummary) {
		const total = STATUS_ORDER.reduce((n, k) => n + kind.by_status[k].count, 0);
		return STATUS_ORDER.map((key) => {
			const c = kind.by_status[key];
			return { key, label: STATUS_LABEL[key], n: c.count, manual: c.manual, w: total ? (c.count / total) * 100 : 0 };
		}).filter((s) => s.n > 0);
	}

	function barLabel(label: string, kind: KindSummary) {
		return `${label}: ` + STATUS_ORDER.map((k) => `${kind.by_status[k].count} ${STATUS_LABEL[k]}`).join(', ');
	}

	const nothingToTrack = $derived(
		summary !== null && summary.goals.total === 0 && summary.milestones.total === 0
	);

	const manualTotal = $derived(
		summary ? summary.goals.manual + summary.milestones.manual : 0
	);

	function fmtDate(iso: string | null): string {
		if (iso === null) return 'No date';
		return new Date(`${iso}T00:00:00`).toLocaleDateString('en-GB', {
			day: '2-digit',
			month: 'short'
		});
	}

	function fmtAsOf(iso: string): string {
		const d = new Date(iso);
		const date = d.toLocaleDateString('en-GB', {
			day: '2-digit',
			month: 'short',
			year: 'numeric',
			timeZone: 'UTC'
		});
		const time = d.toLocaleTimeString('en-GB', {
			hour: '2-digit',
			minute: '2-digit',
			timeZone: 'UTC'
		});
		return `${date} · ${time} UTC`;
	}
</script>

<PageHeader
	title="Dashboard"
	description="The term's work at a glance — and which statuses someone set by hand."
/>

{#if failed}
	<ErrorState onretry={load} />
{:else if !summary}
	<PageSkeleton />
{:else if nothingToTrack}
	<EmptyState
		icon="dashboard"
		title="Nothing to track yet"
		message="Add a goal and break it into milestones, and the board fills in as work moves."
	/>
{:else}
	<section class="board" aria-label="Status board">
		{#if headline}
			<!-- The Big Read: the term's next dated commitment as one wide fill
			     climbing toward its date flag. Milestone fills are real task
			     percent; goal fills are the elapsed share of the window. -->
			<div class="headline">
				<div class="head-top">
					<span class="kind">{'percent_complete' in headline ? 'Milestone' : 'Goal'}</span>
					<span class="htitle">{headline.title}</span>
					<span class="hdate fig">{fmtDate(headline.target_date)}</span>
				</div>
				<div
					class="fill"
					data-status={headline.status}
					style="--pct: {headlinePct(headline)}%"
					role="img"
					aria-label={`${headline.title}: ${headlinePct(headline)}% of the way to ${fmtDate(headline.target_date)}.`}
				>
					<span class="fill-bar"></span>
				</div>
			</div>
		{/if}
		<ul class="legend">
			{#each STATUS_ORDER as key (key)}
				<li class="lg"><i class="dot dot-{key}" aria-hidden="true"></i>{STATUS_LABEL[key]}</li>
			{/each}
		</ul>

		<div class="thermos">
			{#each kindRows as row (row.label)}
				{@const segs = segments(row.data)}
				<div class="thermo">
					<div class="thermo-top">
						<span class="rlabel">{row.label}</span>
						<span class="thermo-total">
							<span class="fig">{row.data.total}</span>
							{#if row.data.manual > 0}
								<span class="thermo-man"><HoldMark /> {row.data.manual} by hand</span>
							{/if}
						</span>
					</div>
					<div class="thermo-bar" role="img" aria-label={barLabel(row.label, row.data)}>
						{#each segs as s (s.key)}
							<span class="seg seg-{s.key}" style="width: {s.w}%"></span>
						{/each}
					</div>
				</div>
			{/each}
		</div>

		{#if summary.manually_set.length > 0}
			<div class="mcols">
				<span>Target date</span>
				<span>Set by hand</span>
				<span>Status</span>
			</div>
			<ul class="mrows">
				{#each summary.manually_set as item (item.id)}
					<li class="mrow">
						<span class="fig date">{fmtDate(item.target_date)}</span>
						<span class="title">
							<HoldMark />
							<span class="kind">{item.kind === 'goal' ? 'Goal' : 'Milestone'}</span>
							{item.title}
						</span>
						<span class="st">
							<i class="sq sq-{item.status}" aria-hidden="true"></i>
							{STATUS_LABEL[item.status]}
							<span class="auto fig">computed {STATUS_LABEL[item.automatic_status]}</span>
						</span>
					</li>
				{/each}
			</ul>
		{:else}
			<p class="mempty">Nothing set by hand — every status is computed.</p>
		{/if}

		<footer class="foot">
			<span class="fig">{fmtAsOf(summary.as_of)}</span>
			<span>{manualTotal} manually set</span>
		</footer>
	</section>
{/if}

<style>
	/* The board: one surface panel holding the term's thermometers — each
	   entity type a segmented fill over its real status counts, on the poster's
	   own stock with a riso-green rule instead of the old ink spine. */
	.board {
		background: var(--minerva-surface);
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
		box-shadow: 0 1px 3px color-mix(in oklch, var(--minerva-fg) 6%, transparent);
		overflow: hidden;
	}

	/* The headline distance bar — the product's signature. */
	.headline {
		padding: 20px 24px 2px;
	}

	.head-top {
		display: flex;
		align-items: baseline;
		gap: var(--minerva-space-3);
		margin-bottom: var(--minerva-space-3);
		min-width: 0;
	}

	.kind {
		flex: 0 0 auto;
		font-size: 10.5px;
		font-weight: 600;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--minerva-fg-muted);
	}

	.htitle {
		flex: 1;
		min-width: 0;
		font-family: var(--minerva-font-display);
		font-size: 17px;
		font-weight: 700;
		letter-spacing: -0.01em;
	}

	.hdate {
		flex: 0 0 auto;
		font-size: 13px;
		color: var(--minerva-fg-muted);
	}

	.headline .fill {
		height: 16px;
	}

	.legend {
		display: flex;
		flex-wrap: wrap;
		gap: 8px 18px;
		list-style: none;
		margin: 0;
		padding: 16px 24px 4px;
	}

	.lg {
		display: flex;
		align-items: center;
		gap: 7px;
		font-size: 11px;
		font-weight: 600;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--minerva-fg-muted);
	}

	.dot {
		width: 10px;
		height: 10px;
		flex: none;
		border-radius: var(--minerva-radius-pill);
	}

	.dot-on_track {
		background: var(--minerva-status-on-track);
	}

	.dot-at_risk {
		background: var(--minerva-status-at-risk);
	}

	.dot-off_track {
		background: var(--minerva-status-off-track);
	}

	.dot-complete {
		background: var(--minerva-status-complete);
	}

	.thermos {
		display: flex;
		flex-direction: column;
		gap: 18px;
		padding: 16px 24px 22px;
	}

	.thermo-top {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 12px;
		margin-bottom: 8px;
	}

	.rlabel {
		font-family: var(--minerva-font-display);
		font-size: 15px;
		font-weight: 700;
		letter-spacing: 0;
		color: var(--minerva-fg);
	}

	.thermo-total {
		display: flex;
		align-items: baseline;
		gap: 10px;
	}

	.thermo-total .fig {
		font-size: 22px;
		font-weight: 500;
		line-height: 1;
	}

	.thermo-man {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		font-size: 11.5px;
		color: var(--minerva-fg-muted);
		white-space: nowrap;
	}

	/* The thermometer: a rounded track filled by status-coloured segments whose
	   widths are the true share of that type's items. */
	.thermo-bar {
		display: flex;
		height: 16px;
		border-radius: var(--minerva-radius-pill);
		background: color-mix(in oklch, var(--minerva-fg) 8%, transparent);
		overflow: hidden;
	}

	.seg {
		height: 100%;
		min-width: 6px;
	}

	.seg + .seg {
		box-shadow: inset 2px 0 0 var(--minerva-surface);
	}

	.seg-on_track {
		background: var(--minerva-status-on-track);
	}

	.seg-at_risk {
		background: var(--minerva-status-at-risk);
	}

	.seg-off_track {
		background: var(--minerva-status-off-track);
	}

	.seg-complete {
		background: var(--minerva-status-complete);
	}

	.mcols {
		display: grid;
		grid-template-columns: 96px minmax(0, 1fr) 248px;
		padding: 10px 24px;
		border-top: 1px solid var(--minerva-border);
		border-bottom: 1px solid var(--minerva-border);
		font-size: 10.5px;
		font-weight: 600;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--minerva-fg-muted);
	}

	.mrow {
		display: grid;
		grid-template-columns: 96px minmax(0, 1fr) 248px;
		align-items: center;
		padding: 12px 24px;
		border-bottom: 1px solid var(--minerva-border);
		/* A row a person set by hand keeps the pen-blue wash of the manual mark. */
		background: color-mix(in oklch, var(--minerva-manual) 13%, transparent);
	}

	.mrow:last-child {
		border-bottom: none;
	}

	.date {
		font-size: 14px;
		font-weight: 500;
	}

	.title {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
		font-size: 14.5px;
		font-weight: 500;
	}

	.title .kind {
		flex: none;
		font-size: 10.5px;
		font-weight: 600;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--minerva-fg-muted);
	}

	.st {
		display: flex;
		align-items: center;
		gap: 8px;
		font-size: 12px;
		font-weight: 600;
		letter-spacing: 0.08em;
		text-transform: uppercase;
	}

	.st .sq {
		width: 10px;
		height: 10px;
		flex: none;
		border-radius: var(--minerva-radius-pill);
	}

	.st .sq-on_track {
		background: var(--minerva-status-on-track);
	}

	.st .sq-at_risk {
		background: var(--minerva-status-at-risk);
	}

	.st .sq-off_track {
		background: var(--minerva-status-off-track);
	}

	.st .sq-complete {
		background: var(--minerva-status-complete);
	}

	.st .auto {
		margin-left: auto;
		font-family: var(--minerva-font-figures);
		font-size: 11px;
		font-weight: 400;
		letter-spacing: 0;
		text-transform: none;
		color: var(--minerva-fg-muted);
		white-space: nowrap;
	}

	.mempty {
		padding: 18px 24px;
		margin: 0;
		font-size: 13.5px;
		color: var(--minerva-fg-muted);
	}

	.foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px 16px;
		flex-wrap: wrap;
		padding: 12px 24px;
		border-top: 1px solid var(--minerva-border);
		font-size: 11px;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--minerva-fg-muted);
	}

	/* Narrow screens: the legend wraps, thermometers stay full-width, and the
	   manually-set rows stack date/status over the title. */
	@media (max-width: 899.98px) {
		.headline,
		.legend,
		.thermos {
			padding-left: 16px;
			padding-right: 16px;
		}

		.mcols {
			display: none;
		}

		.mrow {
			grid-template-columns: minmax(0, 1fr) auto;
			grid-template-areas:
				'date st'
				'title title';
			row-gap: 6px;
			padding: 12px 16px;
		}

		.date {
			grid-area: date;
		}

		.title {
			grid-area: title;
		}

		.st {
			grid-area: st;
			flex-wrap: wrap;
			justify-content: flex-end;
		}

		.st .auto {
			margin-left: 0;
			width: 100%;
			text-align: right;
		}
	}
</style>
