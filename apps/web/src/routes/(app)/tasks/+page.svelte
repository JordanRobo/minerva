<script lang="ts">
	import { onMount } from 'svelte';
	import { Tabs } from 'bits-ui';
	import { TRIGGERS, type DndEvent } from 'svelte-dnd-action';
	import PageHeader from '#lib/components/ui/PageHeader.svelte';
	import Button from '#lib/components/ui/Button.svelte';
	import BoardColumn from '#lib/components/board/BoardColumn.svelte';
	import AddTaskPanel from '#lib/components/board/AddTaskPanel.svelte';
	import PageSkeleton from '#lib/components/ui/PageSkeleton.svelte';
	import EmptyState from '#lib/components/states/EmptyState.svelte';
	import ErrorState from '#lib/components/states/ErrorState.svelte';
	import FormAlert from '#lib/components/ui/FormAlert.svelte';
	import ConfirmDialog from '#lib/components/ui/ConfirmDialog.svelte';
	import { apiRequest } from '#lib/api';
	import type { MilestonePage, Task, TaskPage, TaskStatus } from '#lib/server/api';
	import { can } from '#lib/permissions';
	import { TASK_STATUSES, taskStatusLabel } from '#lib/task-status';
	import { needsBlockedConfirm, blockedMoveConfirm, moveErrorMessage } from '#lib/task-move';
	import type { PageProps } from './$types';

	// Roadmap 4.1 steps 2–4: the board. One request per column on mount (limit
	// 50); "Show more" appends the next page. Staff and Admin move cards with
	// the per-card menu or, at 900px and above, by dragging — both are an
	// optimistic PATCH rolled back exactly on failure; Read-only gets no
	// controls at all (the server still enforces the role).
	type ColumnDef = { status: TaskStatus; label: string };

	// The labels live in #lib/task-status (shared with the task detail page).
	const COLUMNS: ColumnDef[] = TASK_STATUSES.map((status) => ({
		status,
		label: taskStatusLabel(status)
	}));

	const PAGE_SIZE = 50;

	interface ColState {
		tasks: Task[];
		total: number;
		moreBusy: boolean;
		moreError: string | null;
	}

	function freshCol(): ColState {
		return { tasks: [], total: 0, moreBusy: false, moreError: null };
	}

	let cols = $state<Record<TaskStatus, ColState>>({
		backlog: freshCol(),
		to_do: freshCol(),
		in_progress: freshCol(),
		done: freshCol()
	});
	let loading = $state(true);
	let loadError = $state(false);

	// Milestone titles for the card tags: a task response carries milestone_id
	// but not its title, so the board resolves it from the milestone list.
	// shortcut: fetched once on mount, first 200 milestones; if a tag goes
	// missing past those bounds, move the title into the task response (D17).
	let msTitles = $state<Record<string, string>>({});

	let { data }: PageProps = $props();
	const canMove = $derived(can(data.user.role, 'edit'));

	// 4.6: the create-task panel; insertTask lands the new card.
	let panelOpen = $state(false);

	// Step 3: moving cards. One in-flight move per card — the menu trigger
	// disables itself while its card is pending (movingIds). Failures surface
	// as a visible notice; successes go to the aria-live region only.
	let movingIds = $state<Record<string, boolean>>({});
	let notice = $state<string | null>(null);
	let liveMsg = $state('');
	// One-shot Undo for the last successful move (critique P3): the row lives
	// in the notice area; a new move (or a failed one) replaces or clears it.
	let undo = $state<{ task: Task; from: TaskStatus; to: TaskStatus } | null>(null);
	let pendingMove = $state<{ task: Task; from: TaskStatus; to: TaskStatus } | null>(null);
	// A plain counter (not $state): it only guards stale refresh batches.
	let refreshGen = 0;
	// Step 4: drag-and-drop (svelte-dnd-action zones live in BoardColumn). A
	// drop restores these pre-drag column arrays and hands off to requestMove,
	// so drag and menu share one move path. Null while no drag is in flight;
	// a plain let — nothing rendered reads it directly.
	let dragSnapshots: Record<TaskStatus, Task[]> | null = null;

	const allEmpty = $derived(COLUMNS.every((c) => cols[c.status].total === 0));

	onMount(loadAll);

	async function loadAll() {
		loading = true;
		loadError = false;
		const msPromise = apiRequest<MilestonePage>('GET', '/api/milestones?limit=200&offset=0');
		const results = await Promise.all(
			COLUMNS.map((c) =>
				apiRequest<TaskPage>('GET', `/api/tasks?status=${c.status}&limit=${PAGE_SIZE}&offset=0`)
			)
		);
		results.forEach((res, i) => {
			if (res.ok) {
				const col = cols[COLUMNS[i].status];
				col.tasks = res.data.items;
				col.total = res.data.total;
			} else {
				loadError = true;
			}
		});
		loading = false;
		// A failed milestone fetch only costs the card tags, never the board.
		const msRes = await msPromise;
		if (msRes.ok) for (const m of msRes.data.items) msTitles[m.id] = m.title;
	}

	async function showMore(status: TaskStatus) {
		const col = cols[status];
		if (col.moreBusy || col.tasks.length >= col.total) return;
		col.moreBusy = true;
		col.moreError = null;
		const res = await apiRequest<TaskPage>(
			'GET',
			`/api/tasks?status=${status}&limit=${PAGE_SIZE}&offset=${col.tasks.length}`
		);
		if (res.ok) {
			// A task can move columns between requests, so the next page may
			// repeat or skip ids: dedupe by id and re-sort by the server order
			// key instead of trusting append order.
			const seen = new Set(col.tasks.map((t) => t.id));
			for (const t of res.data.items) if (!seen.has(t.id)) col.tasks.push(t);
			col.tasks.sort(byServerOrder);
		} else {
			col.moreError = "Couldn't load more tasks.";
		}
		col.moreBusy = false;
	}

	// The server's default order: target date ascending NULLS LAST, then
	// created_at, then id. `YYYY-MM-DD` compares correctly as a string;
	// created_at needs Date.parse (the API's fractional-second precision
	// varies); uuid string compare matches Postgres byte order.
	function byServerOrder(a: Task, b: Task): number {
		if (a.target_date !== b.target_date) {
			if (a.target_date === null) return 1;
			if (b.target_date === null) return -1;
			return a.target_date < b.target_date ? -1 : 1;
		}
		const ca = Date.parse(a.created_at);
		const cb = Date.parse(b.created_at);
		if (ca !== cb) return ca - cb;
		return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
	}

	// Push and re-sort by the server order key — status is not part of it, so
	// this lands a card exactly where the server would put it. Moves and
	// creates both use it.
	function pushSorted(col: ColState, task: Task) {
		col.tasks.push(task);
		col.tasks.sort(byServerOrder);
	}

	function insertTask(task: Task) {
		const col = cols[task.status];
		col.total += 1;
		liveMsg = `Added "${task.title}".`;
		const last = col.tasks[col.tasks.length - 1];
		// If the card would sort past the loaded tail of a column with more
		// pages, only the count changes — "Show more" fetches it.
		if (last && col.tasks.length < col.total && byServerOrder(task, last) > 0) return;
		pushSorted(col, task);
		landCard(task.id);
	}

	// Make a just-moved/created card findable: an ink wash on the card and
	// the shortest scroll that brings it into view (the one authored moment;
	// reduced-motion drops the wash, the scroll stays).
	let landedId = $state<string | null>(null);

	function landCard(id: string) {
		landedId = id;
		// rAF: the card may have been pushed to the list on this very tick.
		requestAnimationFrame(() => {
			const sel = `[data-card="${id}"]`;
			const el = window.matchMedia('(min-width: 900px)').matches
				? document.querySelector(`.board-desktop ${sel}`)
				: document.querySelector(`.board-mobile ${sel}`);
			el?.scrollIntoView({ block: 'nearest' });
		});
		setTimeout(() => {
			if (landedId === id) landedId = null;
		}, 900);
	}

	function requestMove(task: Task, to: TaskStatus) {
		if (movingIds[task.id]) return;
		undo = null;
		// Moving a blocked task forward needs an explicit "yes" — never for
		// Backlog or To do.
		if (needsBlockedConfirm(task.is_blocked, to)) {
			pendingMove = { task, from: task.status, to };
		} else {
			executeMove(task, task.status, to);
		}
	}

	async function executeMove(task: Task, from: TaskStatus, to: TaskStatus) {
		if (movingIds[task.id]) return;
		movingIds[task.id] = true;
		notice = null;

		const src = cols[from];
		const dst = cols[to];
		removeFrom(src, task.id);
		task.status = to; // keyed each keeps the same card object in both trees
		pushSorted(dst, task);
		dst.total += 1;

		const res = await apiRequest<Task>('PATCH', `/api/tasks/${task.id}/status`, { status: to });
		movingIds[task.id] = false;

		if (res.ok) {
			Object.assign(task, res.data); // the server's word wins (is_blocked, updated_at, …)
			liveMsg = `Moved "${task.title}" to ${taskStatusLabel(to)}.`;
			undo = { task, from, to };
			landCard(task.id);
			// Done moves recompute statuses (blockers, rollups): refresh
			// silently so badges and counts catch up without a skeleton flash.
			if (from === 'done' || to === 'done') silentRefresh();
		} else if (res.status === 404) {
			// Deleted underneath us: the card is gone, not rolled back.
			removeFrom(dst, task.id);
			notice = `"${task.title}" no longer exists.`;
		} else {
			// Exact rollback: the card goes home and both counts give back.
			removeFrom(dst, task.id);
			task.status = from;
			pushSorted(src, task);
			src.total += 1;
			notice = moveErrorMessage(res);
		}
	}

	function removeFrom(col: ColState, id: string) {
		const i = col.tasks.findIndex((t) => t.id === id);
		if (i !== -1) {
			col.tasks.splice(i, 1);
			col.total -= 1;
		}
	}

	function confirmPendingMove() {
		const mv = pendingMove;
		pendingMove = null;
		if (mv) executeMove(mv.task, mv.from, mv.to);
	}

	// The Undo button re-runs the shared move path back to `from` — never
	// requestMove, so an undo is never gated by the blocked confirm.
	function undoMove() {
		const u = undo;
		undo = null;
		if (u) executeMove(u.task, u.to, u.from);
	}

	// The shared blocked-move wording (#lib/task-move) — the detail page's
	// status picker uses the same helper.
	const confirmText = $derived(pendingMove ? blockedMoveConfirm(pendingMove.task.title, pendingMove.to) : null);

	function handleDndConsider(e: CustomEvent<DndEvent<Task & Record<string, unknown>>>, status: TaskStatus) {
		if (e.detail.info.trigger === TRIGGERS.DRAG_STARTED) {
			dragSnapshots = {
				backlog: [...cols.backlog.tasks],
				to_do: [...cols.to_do.tasks],
				in_progress: [...cols.in_progress.tasks],
				done: [...cols.done.tasks]
			};
		}
		// The library's items carry its placeholder for the dragged card;
		// applying them is what lets the original card leave the DOM and the
		// drag arm. The gap renders as an empty li (BoardColumn).
		cols[status].tasks = e.detail.items;
	}

	function handleDndFinalize(e: CustomEvent<DndEvent<Task & Record<string, unknown>>>, status: TaskStatus) {
		if (dragSnapshots) {
			const snap = dragSnapshots;
			COLUMNS.forEach((c) => {
				cols[c.status].tasks = snap[c.status];
			});
			dragSnapshots = null;
		}
		// Only the destination zone reports DROPPED_INTO_ZONE. A cross-column
		// drop is exactly the menu's move (optimistic, rollback, blocked
		// confirm, Done refresh); a same-column drop restores and stops — no
		// request, because order inside a column is server-fixed.
		if (e.detail.info.trigger === TRIGGERS.DROPPED_INTO_ZONE) {
			const task = COLUMNS.map((c) => cols[c.status].tasks.find((t) => t.id === e.detail.info.id)).find(
				(t): t is Task => !!t
			);
			if (task && task.status !== status) requestMove(task, status);
		}
	}

	// Re-fetch each column at its currently loaded size after a Done-column
	// move. The generation counter drops stale batches if two refreshes overlap.
	async function silentRefresh() {
		const gen = ++refreshGen;
		const results = await Promise.all(
			COLUMNS.map((c) => {
				const limit = Math.max(cols[c.status].tasks.length, 1);
				return apiRequest<TaskPage>('GET', `/api/tasks?status=${c.status}&limit=${limit}&offset=0`);
			})
		);
		if (gen !== refreshGen) return;
		// A drag in flight owns the column arrays (its placeholder lives in
		// them); applying a fresh batch now would desync the zones, so drop
		// this one — the next Done move re-fetches.
		if (dragSnapshots) return;
		results.forEach((res, i) => {
			if (res.ok) {
				const col = cols[COLUMNS[i].status];
				col.tasks = res.data.items;
				col.total = res.data.total;
			}
		});
	}
</script>

{#snippet addTask()}
	<Button variant="primary" onclick={() => (panelOpen = true)}>Add task</Button>
{/snippet}

<PageHeader title="Tasks" description="The day-to-day work, on one board." actions={canMove ? addTask : undefined} />

<!-- Successes announce here; failures get the visible notice below (its
     role=alert already announces). -->
<div class="vh" aria-live="polite">{liveMsg}</div>

{#if notice}
	<div class="notices">
		<FormAlert>{notice}</FormAlert>
	</div>
{/if}

{#if undo}
	<div class="undo-row">
		<span>Moved "{undo.task.title}" to {taskStatusLabel(undo.to)}.</span>
		<Button variant="ghost" onclick={undoMove}>Undo</Button>
	</div>
{/if}

{#if loading}
	<PageSkeleton />
{:else if loadError}
	<ErrorState level={2} title="Couldn't load the board" onretry={loadAll} />
{:else if allEmpty}
	<EmptyState
		icon="task"
		title="No tasks yet"
		message={canMove ? 'Add your first task to get started.' : 'Ask a staff member to add one.'}
		actions={canMove ? addTask : undefined}
	/>
{:else}
	<!-- Both layout trees stay mounted and CSS switches them at the shell's
	     900px breakpoint (the house convention); the id prefixes keep the two
	     aria-labelledby targets distinct. -->
	<div class="board-desktop">
		<div class="h-scroll">
			<div class="board">
				{#each COLUMNS as col (col.status)}
					<BoardColumn
						label={col.label}
						status={col.status}
						id={`board-col-${col.status}`}
						tasks={cols[col.status].tasks}
						total={cols[col.status].total}
						moreBusy={cols[col.status].moreBusy}
						moreError={cols[col.status].moreError}
						onshowmore={() => showMore(col.status)}
						moveTargets={COLUMNS.filter((c) => c.status !== col.status)}
						onmove={canMove ? requestMove : undefined}
						movingIds={movingIds}
						milestones={msTitles}
						highlightId={landedId}
						dragEnabled={canMove}
						ondndconsider={(e) => handleDndConsider(e, col.status)}
						ondndfinalize={(e) => handleDndFinalize(e, col.status)}
					/>
				{/each}
			</div>
		</div>
	</div>

	<div class="board-mobile">
		<!-- bits-ui Tabs has no default selection: without an initial value the
		     first panel would stay hidden until a tab is tapped. -->
		<Tabs.Root value={COLUMNS[0].status}>
			<Tabs.List>
				{#snippet child({ props })}
					<div {...props} class="tablist">
						{#each COLUMNS as col (col.status)}
							<Tabs.Trigger value={col.status}>
								{#snippet child({ props })}
									<button {...props} class="tab hand-underline">
										<span class="sq" data-tone={col.status} aria-hidden="true"></span>
										<span>{col.label}</span>
										<span class="fig count">{cols[col.status].total}</span>
									</button>
								{/snippet}
							</Tabs.Trigger>
						{/each}
					</div>
				{/snippet}
			</Tabs.List>
			{#each COLUMNS as col (col.status)}
				<Tabs.Content value={col.status}>
					{#snippet child({ props })}
						<div {...props} class="tab-panel">
							<BoardColumn
								label={col.label}
								status={col.status}
								id={`board-tab-${col.status}`}
								tasks={cols[col.status].tasks}
								total={cols[col.status].total}
								moreBusy={cols[col.status].moreBusy}
								moreError={cols[col.status].moreError}
								onshowmore={() => showMore(col.status)}
								moveTargets={COLUMNS.filter((c) => c.status !== col.status)}
								onmove={canMove ? requestMove : undefined}
								movingIds={movingIds}
								milestones={msTitles}
								highlightId={landedId}
							/>
						</div>
					{/snippet}
				</Tabs.Content>
			{/each}
		</Tabs.Root>
	</div>
{/if}

<!-- Only reachable while a card is rendered, so it lives outside the layout
     branches; `open` stays false until requestMove parks a blocked move. -->
<ConfirmDialog
	open={pendingMove !== null}
	title={confirmText?.title ?? ''}
	message={confirmText?.message ?? ''}
	confirmLabel={confirmText?.confirmLabel}
	onConfirm={confirmPendingMove}
	onClose={() => {
		pendingMove = null;
	}}
/>

<!-- 4.6: the create panel (its own discard confirm lives inside it). -->
<AddTaskPanel bind:open={panelOpen} onCreated={insertTask} />

<style>
	.notices {
		margin-bottom: var(--minerva-space-4);
	}

	/* Undo row (critique P3): the notice slot for the last successful move —
	   surface, hairline, muted text, one ghost action. */
	.undo-row {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--minerva-space-3);
		margin-bottom: var(--minerva-space-4);
		padding: var(--minerva-space-2) var(--minerva-space-3);
		font-size: 13.5px;
		background: var(--minerva-surface);
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
	}

	/* Both trees mounted, CSS switches at the shell's 900px breakpoint. */
	.board-desktop {
		display: none;
	}

	.board-mobile {
		display: block;
	}

	@media (min-width: 900px) {
		/* Fixed-height mode (base.css): the board fills what PageHeader and any
		   notices leave, so this is a flex column down to the grid. */
		.board-desktop {
			display: flex;
			flex-direction: column;
			flex: 1;
			min-height: 0;
			/* Let the grid's min width scroll inside .h-scroll instead of
			   widening the chain past the viewport below ~1056px. */
			min-width: 0;
		}

		.board-mobile {
			display: none;
		}
	}

	/* Only ever laid out inside .board-desktop (the fixed-mode desktop tree),
	   so these flex rules are inert on mobile and in the other states. */
	.h-scroll {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-height: 0;
		/* The grid keeps its natural min width (4 x 240px + gaps) and scrolls
		   inside this box; the box itself must be allowed to shrink. */
		min-width: 0;
	}

	/* The min column width is what makes .h-scroll earn its keep between 900
	   and ~1050px: the box scrolls sideways, the page never does. */
	.board {
		display: grid;
		grid-template-columns: repeat(4, minmax(240px, 1fr));
		gap: var(--minerva-space-4);
		flex: 1;
		min-height: 0;
		align-items: stretch;
	}

	/* Mobile tabs mirror NavRow's text-tab treatment (hand marker under the
	   active tab); overflow-x guards very narrow phones. */
	.tablist {
		display: flex;
		align-items: stretch;
		gap: var(--minerva-space-7);
		border-bottom: var(--minerva-border-w) solid var(--minerva-border);
		overflow-x: auto;
	}

	.tab {
		display: inline-flex;
		align-items: center;
		gap: var(--minerva-space-2);
		min-height: var(--minerva-control-h);
		font-size: 14px;
		color: var(--minerva-fg-muted);
		cursor: pointer;
		/* Long labels stay on one line; the strip scrolls sideways instead. */
		flex: 0 0 auto;
		white-space: nowrap;
	}

	/* The tab already wears the column's identity (square, label, count), so
	   the panel's head is a duplicate — hide it. The section keeps its name:
	   aria-labelledby computes from display:none targets. */
	.board-mobile :global(.col-head) {
		display: none;
	}

	/* The hand underline is mounted on every tab; inactive tabs keep it
	   invisible (Bits UI marks the active one with data-state). */
	.tab:not([data-state='active'])::after {
		opacity: 0;
	}

	.tab[data-state='active'] {
		color: var(--minerva-fg);
		font-weight: 600;
		--hu-color: var(--minerva-brand-tick);
	}

	.count {
		font-size: 12.5px;
	}

	.tab-panel {
		padding-top: var(--minerva-space-4);
	}
</style>
