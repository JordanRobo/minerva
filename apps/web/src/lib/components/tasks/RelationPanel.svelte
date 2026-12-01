<script lang="ts">
	import { tick } from 'svelte';
	import Button from '../ui/Button.svelte';
	import FormAlert from '../ui/FormAlert.svelte';
	import Select from '../ui/Select.svelte';
	import Combobox from '../ui/Combobox.svelte';
	import Icon from '../icons/Icon.svelte';
	import { apiRequest } from '$lib/api';
	import type { TaskPage, TaskRelation } from '$lib/server/api';
	import { taskStatusLabel } from '$lib/task-status';
	import { RELATION_TYPE_OPTIONS, relationErrorMessage } from '$lib/task-relations';

	// Roadmap 4.2: the task detail page's relations panel (3.6 API). Reads and
	// writes live entirely here; the page owns the task itself, so every
	// success ends with a task re-read through `onrefresh` (the Blocked badge,
	// is_blocked and the stamps must reflect the server's fresh word).
	// The list is fetched separately from the task: a failed relations read
	// must not fail the page (the milestone-title principle), so it shows an
	// in-panel retry instead. `onrefresh` resolves false when the task is gone
	// and the page has switched to its not-found state.
	let {
		taskId,
		canEdit = false,
		onannounce,
		onnotice,
		onrefresh,
		...rest
	}: {
		taskId: string;
		canEdit?: boolean;
		/** Successes for the page's visually hidden polite live region. */
		onannounce?: (msg: string) => void;
		/** Visible failures for the page's under-header notice region. */
		onnotice?: (msg: string) => void;
		/** Re-reads the task into page state; false once the page is not-found. */
		onrefresh?: () => Promise<boolean>;
	} & Record<string, unknown> = $props();

	let relations = $state<TaskRelation[]>([]);
	let loading = $state(true);
	let failed = $state(false);
	// A plain counter (the page's pattern): it drops stale list responses when
	// the id changes mid-flight, so navigating between tasks never shows the
	// other's relations.
	let gen = 0;

	// One relation request in flight at a time — the form and every remove
	// control disable while pending.
	let busy = $state(false);

	const ADD_MSG = {
		notFound: 'That task no longer exists.',
		permission: "You don't have permission to edit tasks.",
		generic: 'Something went wrong adding the relation. Please try again.'
	};
	const REMOVE_MSG = {
		notFound: 'That task no longer exists.',
		permission: "You don't have permission to edit tasks.",
		generic: 'Something went wrong removing the relation. Please try again.'
	};

	// --- add form ---
	let typeValue = $state('');
	let pickId = $state('');
	let pickQuery = $state('');
	let pickOptions = $state<{ value: string; label: string; description?: string }[]>([]);
	let pickLoading = $state(false);
	let addError = $state<string | null>(null);
	let alertEl: HTMLDivElement | null = $state(null);
	// The picker's own guards: a timer for the ~250 ms debounce and a plain
	// counter that drops responses the user has already typed past.
	let searchTimer: ReturnType<typeof setTimeout> | undefined;
	let searchGen = 0;

	const GROUPS = [
		{ type: 'blocked_by', label: 'Blocked by' },
		{ type: 'blocks', label: 'Blocks' },
		{ type: 'relates_to', label: 'Related to' }
	];

	const groups = $derived.by(() => {
		const known = GROUPS.map((g) => ({
			type: g.type,
			label: g.label,
			rows: relations.filter((r) => r.relation_type === g.type)
		})).filter((g) => g.rows.length > 0);
		// The server enum is extensible: anything unknown still lists, never as
		// a raw code.
		const other = relations.filter((r) => !GROUPS.some((g) => g.type === r.relation_type));
		if (other.length > 0) known.push({ type: 'other', label: 'Other relations', rows: other });
		return known;
	});

	// Reset + reload keyed on the task alone. Reading pickOptions here would make
	// every search-result update re-run the effect and wipe the half-filled form.
	$effect(() => {
		typeValue = '';
		addError = null;
		clearPicker(); // also drops a picked label still sitting in the box
		load(taskId);
	});

	// Seed the picker's default list once for an edit role (empty query = first 20).
	$effect(() => {
		if (canEdit) void fetchTasks('');
	});

	async function load(id: string) {
		const g = ++gen;
		loading = true;
		failed = false;
		const res = await apiRequest<TaskRelation[]>('GET', `/api/tasks/${id}/relations`);
		if (g !== gen) return;
		if (res.ok) relations = res.data;
		else relations = [];
		loading = false;
		if (!res.ok) failed = true;
	}

	async function fetchTasks(q: string) {
		const g = ++searchGen;
		pickLoading = true;
		const res = await apiRequest<TaskPage>('GET', '/api/tasks?limit=20' + (q ? `&q=${encodeURIComponent(q)}` : ''));
		if (g !== searchGen) return;
		pickLoading = false;
		// The current task can't relate to itself; the server would refuse,
		// the picker just never offers it.
		pickOptions = res.ok
			? res.data.items
					.filter((t) => t.id !== taskId)
					.map((t) => ({ value: t.id, label: t.title, description: taskStatusLabel(t.status) }))
			: [];
	}

	function pickSearch(q: string) {
		clearTimeout(searchTimer);
		// The server caps q at 100 chars; trim first, then clip.
		const term = q.trim().slice(0, 100);
		searchTimer = setTimeout(() => fetchTasks(term), 250);
	}

	async function focusAlert() {
		await tick();
		alertEl?.focus();
	}

	// Bits keeps the picked label in an internal input box that is write-only
	// from the outside: clear the DOM value and replay the 'input' event so the
	// primitive, the wrapper state and the default list all resync to empty.
	function clearPicker() {
		pickId = '';
		pickQuery = '';
		const box = document.getElementById('relation-task') as HTMLInputElement | null;
		if (box && box.value !== '') {
			box.value = '';
			box.dispatchEvent(new Event('input', { bubbles: true }));
		}
	}

	async function addRelation() {
		if (busy) return;
		addError = null;
		if (typeValue === '') {
			addError = 'Choose how the tasks are related.';
			await tick();
			document.getElementById('relation-type')?.focus();
			return;
		}
		if (pickId === '') {
			addError = 'Choose a task to relate to.';
			await tick();
			document.getElementById('relation-task')?.focus();
			return;
		}
		busy = true;
		const res = await apiRequest<TaskRelation>('POST', `/api/tasks/${taskId}/relations`, {
			relation_type: typeValue,
			related_task_id: pickId
		});
		busy = false;
		if (res.ok) {
			typeValue = '';
			clearPicker();
			await load(taskId);
			onannounce?.('Relation added.');
			await onrefresh?.();
		} else if (res.status === 404) {
			// Either task may be the missing one; re-reading ours tells us which.
			if ((await onrefresh?.()) === false) return; // page switched to not-found
			addError = 'That task no longer exists.';
			clearPicker();
			await focusAlert();
		} else {
			addError = relationErrorMessage(res, ADD_MSG);
			await focusAlert();
		}
	}

	async function removeRelation(rel: TaskRelation) {
		if (busy) return;
		busy = true;
		const res = await apiRequest<null>('DELETE', `/api/tasks/${taskId}/relations/${rel.id}`);
		busy = false;
		if (res.ok) {
			relations = relations.filter((r) => r.id !== rel.id);
			onannounce?.('Relation removed.');
			await onrefresh?.();
		} else if (res.status === 404 && res.code === 'relation_not_found') {
			relations = relations.filter((r) => r.id !== rel.id);
			onnotice?.('That relation no longer exists.');
		} else {
			onnotice?.(relationErrorMessage(res, REMOVE_MSG));
			if (res.status === 404) await onrefresh?.(); // our task is gone → page goes not-found
		}
	}
</script>

<section class="panel" aria-labelledby="relations-heading" {...rest}>
	<h2 id="relations-heading">
		Relations
		{#if !loading && !failed}<span class="count">{relations.length}</span>{/if}
	</h2>

	{#if loading}
		<p class="panel-note" role="status">Loading relations…</p>
	{:else if failed}
		<div class="panel-error">
			<FormAlert>Couldn't load the relations.</FormAlert>
			<Button variant="secondary" onclick={() => load(taskId)}>Try again</Button>
		</div>
	{:else if relations.length === 0}
		<p class="none">No relations yet.</p>
	{:else}
		{#each groups as g (g.label)}
			<h3>{g.label}</h3>
			<ul class="rel-list">
				{#each g.rows as rel (rel.id)}
					<li class="rel-row">
						<a class="rel-link" href="/tasks/{rel.related_task.id}">{rel.related_task.title}</a>
						<span class="rel-status">{taskStatusLabel(rel.related_task.status)}</span>
						{#if g.type === 'blocked_by' && rel.related_task.status === 'done'}
							<!-- Mirrors the server rule (is_blocked ignores Done blockers) so
							     the badge and this list tell the same story. -->
							<span class="rel-note">Done — no longer blocking.</span>
						{/if}
						{#if canEdit}
							<!-- No class here: Button spreads {...rest} after its own
							     class, so a passed class would drop the .btn/.ghost base.
							     These removes are styled by `.rel-list button` below. -->
							<Button
								variant="ghost"
								disabled={busy}
								onclick={() => removeRelation(rel)}
								aria-label={`Remove relation with "${rel.related_task.title}"`}
							>
								<Icon name="close" size={16} />
							</Button>
						{/if}
					</li>
				{/each}
			</ul>
		{/each}
	{/if}

	{#if canEdit}
		<h3>Add a relation</h3>
		<div class="add-fields">
			<div class="add-field">
				<label for="relation-type">Relation type</label>
				<Select id="relation-type" bind:value={typeValue} options={RELATION_TYPE_OPTIONS} disabled={busy} />
			</div>
			<div class="add-field">
				<label for="relation-task">Task</label>
				<Combobox
					id="relation-task"
					bind:value={pickId}
					bind:query={pickQuery}
					options={pickOptions}
					loading={pickLoading}
					onsearch={pickSearch}
					placeholder="Search tasks…"
					emptyText="No tasks match."
					disabled={busy}
				/>
			</div>
			<Button variant="secondary" disabled={busy} onclick={addRelation}>Add</Button>
		</div>
		{#if addError}
			<FormAlert bind:ref={alertEl}>{addError}</FormAlert>
		{/if}
	{/if}
</section>

<style>
	/* The detail page's panel chrome, kept consistent with Details and
	   Description (tokens only). */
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

	.panel h3 {
		margin: var(--minerva-space-5) 0 var(--minerva-space-2);
		font-size: 13px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--minerva-fg-muted);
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

	.rel-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: var(--minerva-space-2);
	}

	.rel-row {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 2px 10px;
		min-width: 0;
	}

	/* Underlined even at rest: inside a panel this is a link in running text,
	   not a card title, and the underline is what says so. */
	.rel-link {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		text-decoration: underline;
		text-decoration-color: color-mix(in oklch, var(--minerva-fg) 40%, transparent);
		text-underline-offset: 3px;
		font-size: 14.5px;
	}

	.rel-link:hover {
		text-decoration-color: var(--minerva-fg);
	}

	.rel-status {
		font-size: 13px;
		color: var(--minerva-fg-muted);
	}

	.rel-note {
		font-size: 12.5px;
		color: var(--minerva-fg-muted);
	}

	/* The remove control: 44px square, muted until hovered. The removes are the
	   only buttons inside .rel-list; targeted here rather than via a passed
	   Button class (Button spreads {...rest} over its own base class). */
	:global(.rel-list button) {
		margin-left: auto;
		min-width: var(--minerva-control-h);
		color: var(--minerva-fg-muted);
	}

	:global(.rel-list button:hover) {
		color: var(--minerva-fg);
	}

	.add-fields {
		display: grid;
		gap: var(--minerva-space-3);
		align-items: end;
	}

	@media (min-width: 900px) {
		.add-fields {
			grid-template-columns: 230px minmax(0, 1fr) auto;
		}
	}

	.add-field {
		display: flex;
		flex-direction: column;
		gap: 6px;
		min-width: 0;
	}

	.add-field label {
		font-size: 13px;
		font-weight: 500;
		color: var(--minerva-fg-muted);
	}
</style>
