<script lang="ts">
	import { beforeNavigate, goto } from '$app/navigation';
	import { tick } from 'svelte';
	import PageHeader from '$lib/components/ui/PageHeader.svelte';
	import Button from '$lib/components/ui/Button.svelte';
	import Icon from '$lib/components/icons/Icon.svelte';
	import PageSkeleton from '$lib/components/ui/PageSkeleton.svelte';
	import ErrorState from '$lib/components/states/ErrorState.svelte';
	import Field from '$lib/components/ui/Field.svelte';
	import Input from '$lib/components/ui/Input.svelte';
	import Select from '$lib/components/ui/Select.svelte';
	import FormAlert from '$lib/components/ui/FormAlert.svelte';
	import ConfirmDialog from '$lib/components/ui/ConfirmDialog.svelte';
	import RelationPanel from '$lib/components/tasks/RelationPanel.svelte';
	import CommentPanel from '$lib/components/tasks/CommentPanel.svelte';
	import { apiRequest } from '$lib/api';
	import type { Milestone, PersonSummary, Task, TaskStatus } from '$lib/server/api';
	import { TASK_STATUSES, taskStatusLabel } from '$lib/task-status';
	import { titleValidationError, dateValidationError, taskWriteErrorMessage } from '$lib/task-form';
	import { needsBlockedConfirm, blockedMoveConfirm, moveErrorMessage } from '$lib/task-move';
	import { can } from '$lib/permissions';
	import type { PageProps } from './$types';

	// Roadmap 4.2: the task detail page. Step 1 is the read-only view; step 2
	// adds edit mode (title / description / milestone / due date through PUT)
	// and immediate-save status/assignee pickers for edit roles. Like the board
	// and the admin screens, the data is fetched in the BROWSER on mount through
	// apiRequest (not a server load).
	let { data, params }: PageProps = $props();
	const canEdit = $derived(can(data.user.role, 'edit'));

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

	// --- Edit mode: title, description, milestone, due date (PUT) ---
	let editing = $state(false);
	let formTitle = $state('');
	let formDescription = $state('');
	let formMilestoneId = $state(''); // '' = no milestone
	let formTargetDate = $state(''); // '' = no due date
	let titleError = $state<string | null>(null);
	let dateError = $state<string | null>(null);
	let saveError = $state<string | null>(null);
	let saveError404 = $state(false);
	let saving = $state(false);
	let alertEl: HTMLDivElement | null = $state(null);

	// Milestone options for edit mode, fetched lazily on first entry. shortcut:
	// only the first 200 milestones are offered (the API page cap) — a
	// searchable Combobox is the upgrade when that stops being enough.
	let milestones = $state<Milestone[]>([]);
	let milestonesLoaded = $state(false);
	let milestonesBusy = $state(false);
	let milestonesError = $state<string | null>(null);

	// People for the assignee picker (active only), fetched on mount for edit
	// roles — the picker is usable in view mode, before any edit.
	let people = $state<PersonSummary[]>([]);
	let peopleLoaded = $state(false);
	let peopleBusy = $state(false);
	let peopleError = $state<string | null>(null);

	// --- Immediate-save status/assignee pickers (their own endpoints) ---
	let statusValue = $state<TaskStatus>('backlog');
	let assigneeValue = $state(''); // '' = unassigned
	let pickerPending = $state(false); // one in-flight at a time; both disabled
	let notice = $state<string | null>(null); // under-header failure region
	let liveMsg = $state('');
	let pendingStatusMove = $state<TaskStatus | null>(null); // blocked confirm
	let discardOpen = $state(false);
	// An in-app navigation the dirty form vetoed; Discard continues it. A plain
	// let — only confirmDiscard reads it, nothing rendered depends on it.
	let pendingNav: string | null = null;
	// The comments panel reports its unsent draft / unsaved edit here so the
	// same guard vetoes navigation; the nonce tells it back when a vetoed
	// navigation was discarded and its unsent work should drop.
	let commentDirty = $state(false);
	let commentDiscardNonce = $state(0);

	const statusOptions = TASK_STATUSES.map((s) => ({ value: s, label: taskStatusLabel(s) }));

	const milestoneOptions = $derived.by(() => {
		const opts = [
			{ value: '', label: 'No milestone' },
			...milestones.map((m) => ({ value: m.id, label: m.title }))
		];
		// The current milestone must stay selectable even when it is not in the
		// fetched page (beyond the 200 cap): merge it in under its known title.
		const cur = task?.milestone_id;
		if (cur && !opts.some((o) => o.value === cur)) {
			opts.push({ value: cur, label: milestoneTitle ?? 'Linked milestone' });
		}
		return opts;
	});

	const assigneeOptions = $derived.by(() => {
		const opts = [
			{ value: '', label: 'Unassigned' },
			...people.map((p) => ({ value: p.id, label: p.display_name }))
		];
		// A deactivated current assignee is not in /api/people — keep it shown
		// (and clearable) under its deactivated label.
		const cur = task?.assignee;
		if (cur && !opts.some((o) => o.value === cur.id)) {
			opts.push({ value: cur.id, label: `${cur.display_name} (deactivated)` });
		}
		return opts;
	});

	const dirty = $derived(
		!!task &&
			(formTitle.trim() !== task.title ||
				formDescription !== (task.description ?? '') ||
				formMilestoneId !== (task.milestone_id ?? '') ||
				formTargetDate !== (task.target_date ?? ''))
	);

	$effect(() => {
		load(params.id);
	});

	// The assignee picker is usable in view mode, so its data loads on mount.
	// All four flags guard: a failed fetch must not re-trigger forever (the
	// AddTaskPanel pattern).
	$effect(() => {
		if (canEdit && !peopleLoaded && !peopleBusy && !peopleError) loadPeople();
	});

	function syncPickers() {
		if (!task) return;
		statusValue = task.status;
		assigneeValue = task.assignee?.id ?? '';
	}

	async function load(id: string) {
		exitEdit(); // a new id (or retry) discards any in-flight edit, no confirm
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
			syncPickers();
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

	// --- edit mode ---

	function enterEdit() {
		if (!task || editing) return;
		formTitle = task.title;
		formDescription = task.description ?? '';
		formMilestoneId = task.milestone_id ?? '';
		formTargetDate = task.target_date ?? '';
		titleError = null;
		dateError = null;
		saveError = null;
		saveError404 = false;
		notice = null;
		editing = true;
		loadMilestones();
		void tick().then(() => document.getElementById('task-title')?.focus());
	}

	function exitEdit() {
		editing = false;
		titleError = null;
		dateError = null;
		saveError = null;
		saveError404 = false;
		discardOpen = false;
		pendingNav = null;
	}

	async function loadMilestones() {
		if (milestonesLoaded || milestonesBusy) return;
		milestonesBusy = true;
		milestonesError = null;
		const res = await apiRequest<{ items: Milestone[] }>('GET', '/api/milestones?limit=200');
		milestonesBusy = false;
		if (res.ok) {
			milestones = res.data.items;
			milestonesLoaded = true;
		} else {
			milestonesError = "Couldn't load the milestone list.";
		}
	}

	async function loadPeople() {
		if (peopleLoaded || peopleBusy) return;
		peopleBusy = true;
		peopleError = null;
		const res = await apiRequest<PersonSummary[]>('GET', '/api/people');
		peopleBusy = false;
		if (res.ok) {
			people = res.data;
			peopleLoaded = true;
		} else {
			peopleError = "Couldn't load the people list.";
		}
	}

	const SAVE_MSG = {
		notFound: "That task doesn't exist any more.",
		permission: "You don't have permission to edit tasks.",
		generic: 'Something went wrong saving the task. Please try again.'
	};

	async function save() {
		if (saving || !task) return;
		saveError = null;
		saveError404 = false;
		titleError = titleValidationError(formTitle);
		dateError = dateValidationError(formTargetDate);
		if (titleError) {
			document.getElementById('task-title')?.focus();
			return;
		}
		if (dateError) {
			document.getElementById('task-due')?.focus();
			return;
		}
		saving = true;
		// The PUT requires status and replaces every field, so a stale page must
		// not revert a column change made on the board in the meantime: re-fetch
		// and send the FRESH status. A failed fresh fetch is a normal save
		// failure — nothing is sent.
		const fresh = await apiRequest<Task>('GET', `/api/tasks/${task.id}`);
		if (!fresh.ok) {
			saving = false;
			saveError404 = fresh.status === 404;
			saveError = taskWriteErrorMessage(fresh, SAVE_MSG);
			await tick();
			alertEl?.focus();
			return;
		}
		const res = await apiRequest<Task>('PUT', `/api/tasks/${task.id}`, {
			title: formTitle.trim(),
			status: fresh.data.status,
			description: formDescription.trim() === '' ? null : formDescription,
			milestone_id: formMilestoneId === '' ? null : formMilestoneId,
			target_date: formTargetDate === '' ? null : formTargetDate
		});
		saving = false;
		if (res.ok) {
			const milestoneChanged = res.data.milestone_id !== task.milestone_id;
			task = res.data;
			exitEdit();
			syncPickers();
			notice = null;
			liveMsg = 'Saved.';
			await tick();
			document.getElementById('task-edit-btn')?.focus();
			if (milestoneChanged) {
				milestoneTitle = null;
				if (task.milestone_id) loadMilestone(task.milestone_id, gen);
			}
		} else {
			saveError404 = res.status === 404;
			saveError = taskWriteErrorMessage(res, SAVE_MSG);
			await tick();
			alertEl?.focus();
		}
	}

	function cancelEdit() {
		if (dirty) discardOpen = true;
		else exitEdit();
	}

	// In-app navigation away from a dirty form (or the comments panel's unsent
	// draft / unsaved edit) is vetoed and parked; Discard continues it. While
	// saving, navigation is refused outright. No beforeunload on purpose — a
	// full reload just drops the draft.
	beforeNavigate((nav) => {
		if (saving) {
			nav.cancel();
			return;
		}
		if ((!editing || !dirty) && !commentDirty) return;
		nav.cancel();
		pendingNav = nav.to ? nav.to.url.toString() : null;
		discardOpen = true;
	});

	function confirmDiscard() {
		const dest = pendingNav;
		exitEdit();
		commentDiscardNonce += 1; // drops the comments panel's unsent work too
		if (dest) void goto(dest);
	}

	// --- status picker: optimistic PATCH, exact rollback, blocked confirm ---

	function onStatusPick(to: TaskStatus) {
		if (!task || pickerPending || saving) return;
		if (to === task.status) return;
		if (needsBlockedConfirm(task.is_blocked, to)) pendingStatusMove = to;
		else void executeStatusMove(to);
	}

	async function executeStatusMove(to: TaskStatus) {
		const t = task;
		if (!t || pickerPending) return;
		const from = t.status;
		pickerPending = true;
		notice = null;
		statusValue = to; // optimistic (already set on the direct-pick path)

		const res = await apiRequest<Task>('PATCH', `/api/tasks/${t.id}/status`, { status: to });
		pickerPending = false;

		if (res.ok) {
			task = res.data;
			syncPickers();
			liveMsg = `Moved to ${taskStatusLabel(to)}.`;
			// Re-fetch so is_blocked and the stamps are the server's fresh word.
			void refreshTask(t.id);
		} else if (res.status === 404) {
			// Deleted underneath us: the page becomes not-found, no rollback.
			statusValue = from;
			task = null;
			loading = false;
			notFound = true;
			exitEdit();
		} else {
			statusValue = from; // exact rollback
			notice = moveErrorMessage(res);
		}
	}

	async function refreshTask(id: string) {
		const fresh = await apiRequest<Task>('GET', `/api/tasks/${id}`);
		// Skip if the user is mid-way through another picker action or has
		// moved on to a different task.
		if (fresh.ok && !pickerPending && task?.id === id) {
			task = fresh.data;
			syncPickers();
		}
	}

	// The Relations panel re-reads the task after every successful add/remove
	// (the Blocked badge, is_blocked and the stamps must be the server's fresh
	// word). Resolves false when the task is gone and the page has switched to
	// its not-found state.
	async function refreshTaskNow(): Promise<boolean> {
		const t = task;
		if (!t) return false;
		const res = await apiRequest<Task>('GET', `/api/tasks/${t.id}`);
		if (res.ok) {
			if (task?.id === t.id) {
				task = res.data;
				syncPickers();
			}
			return true;
		}
		if (res.status === 404) {
			task = null;
			loading = false;
			notFound = true;
			exitEdit();
			return false;
		}
		return true;
	}

	function confirmStatusMove() {
		const to = pendingStatusMove;
		pendingStatusMove = null;
		if (to) void executeStatusMove(to);
	}

	// --- assignee picker: PUT / DELETE, rollback on failure ---

	const ASSIGNEE_MSG = {
		notFound: 'That person no longer exists.',
		permission: "You don't have permission to edit tasks.",
		generic: 'Something went wrong updating the assignee. Please try again.'
	};

	async function onAssigneePick(v: string) {
		const t = task;
		if (!t || pickerPending || saving) return;
		if (v === (t.assignee?.id ?? '')) return;
		pickerPending = true;
		notice = null;
		// assigneeValue is already v (the pick set it); roll back on failure.

		const res =
			v === ''
				? await apiRequest<Task>('DELETE', `/api/tasks/${t.id}/assignee`)
				: await apiRequest<Task>('PUT', `/api/tasks/${t.id}/assignee`, { assignee_id: v });
		pickerPending = false;

		if (res.ok) {
			task = res.data;
			syncPickers();
			liveMsg = v === '' ? 'Unassigned.' : `Assigned to ${res.data.assignee?.display_name ?? 'that person'}.`;
		} else if (res.status === 404 && res.code !== 'user_not_found') {
			// The task itself is gone.
			assigneeValue = t.assignee?.id ?? '';
			task = null;
			loading = false;
			notFound = true;
			exitEdit();
		} else {
			assigneeValue = t.assignee?.id ?? ''; // exact rollback
			if (res.status === 404 || res.status === 409) void refreshPeople();
			notice = taskWriteErrorMessage(res, ASSIGNEE_MSG);
		}
	}

	async function refreshPeople() {
		peopleBusy = true;
		const res = await apiRequest<PersonSummary[]>('GET', '/api/people');
		peopleBusy = false;
		if (res.ok) {
			people = res.data;
			peopleLoaded = true;
			peopleError = null;
		}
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

{#snippet editAction()}
	<Button id="task-edit-btn" variant="secondary" onclick={enterEdit}>Edit</Button>
{/snippet}

<PageHeader
	title={task ? task.title : 'Task'}
	secondary={backToTasks}
	actions={canEdit && !editing ? editAction : undefined}
/>

<!-- Successes announce here; picker failures get the visible notice below (its
     role=alert already announces). -->
<div class="vh" aria-live="polite">{liveMsg}</div>

{#if notice}
	<div class="notices">
		<FormAlert>{notice}</FormAlert>
	</div>
{/if}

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
					<dd>
						{#if canEdit}
							<Select
								id="task-status"
								bind:value={statusValue}
								options={statusOptions}
								disabled={pickerPending || saving}
								onchange={onStatusPick}
							/>
						{:else}
							{taskStatusLabel(task.status)}
						{/if}
					</dd>
				</div>
				<div class="row">
					<dt>Assignee</dt>
					<dd>
						{#if canEdit}
							{#if peopleBusy && !peopleLoaded}
								<p class="pickers-note">Loading people…</p>
							{:else if peopleError && !peopleLoaded}
								<div class="pickers-error">
									<FormAlert>{peopleError}</FormAlert>
									<Button variant="secondary" onclick={loadPeople}>Try again</Button>
								</div>
							{:else}
								<Select
									id="task-assignee"
									bind:value={assigneeValue}
									options={assigneeOptions}
									disabled={pickerPending || saving}
									onchange={onAssigneePick}
								/>
							{/if}
						{:else if task.assignee}
							{task.assignee.display_name}{task.assignee.active ? '' : ' (deactivated)'}
						{:else}
							<span class="none">Unassigned</span>
						{/if}
					</dd>
				</div>
				<div class="row">
					<dt>Milestone</dt>
					<dd>
						{#if editing}
							{#if milestonesBusy}
								<p class="pickers-note">Loading milestones…</p>
							{:else if milestonesError}
								<div class="pickers-error">
									<FormAlert>{milestonesError}</FormAlert>
									<Button variant="secondary" onclick={loadMilestones}>Try again</Button>
								</div>
							{:else}
								<Select
									id="task-milestone"
									bind:value={formMilestoneId}
									options={milestoneOptions}
									disabled={saving || !milestonesLoaded}
								/>
							{/if}
						{:else if task.milestone_id}
							<!-- View mode only: the row leads to the milestone page (4.3).
							     The neutral fallback stays the link text while the title
							     is unknown. -->
							<a class="milestone-link" href="/milestones/{task.milestone_id}"
								>{milestoneTitle ?? 'Linked milestone'}</a
							>
						{:else}
							<span class="none">No milestone</span>
						{/if}
					</dd>
				</div>
				<div class="row">
					<dt>Due date</dt>
					<dd>
						{#if editing}
							<Input
								id="task-due"
								type="date"
								bind:value={formTargetDate}
								disabled={saving}
								aria-label="Due date"
								aria-invalid={dateError ? true : undefined}
								aria-describedby={dateError ? 'task-due-error' : undefined}
							/>
							{#if dateError}
								<p class="row-error" id="task-due-error">{dateError}</p>
							{/if}
						{:else if task.target_date}
							<span class="fig">{fmtDate(task.target_date)}</span>
						{:else}
							<span class="none">No due date</span>
						{/if}
					</dd>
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
			<h2 id="task-description-heading">{editing ? 'Edit task' : 'Description'}</h2>
			{#if editing}
				<div class="edit-form">
					<Field
						id="task-title"
						label="Title"
						bind:value={formTitle}
						error={titleError ?? undefined}
						disabled={saving}
					/>
					<Field
						id="task-description"
						label="Description"
						input="textarea"
						rows={4}
						bind:value={formDescription}
						placeholder="Optional details."
						disabled={saving}
					/>
				</div>
			{:else if task.description}
				<!-- Plain text with line breaks kept; Svelte escapes it, so it is
				     never rendered as HTML. -->
				<p class="description">{task.description}</p>
			{:else}
				<p class="none">No description</p>
			{/if}
		</section>

		<!-- DOM order is the mobile layout: it follows the description; at
		     900px the grid areas drop it under the description column. -->
		<div class="relations">
			<RelationPanel
				taskId={task.id}
				{canEdit}
				onannounce={(m) => (liveMsg = m)}
				onnotice={(m) => (notice = m)}
				onrefresh={refreshTaskNow}
			/>
		</div>

		<!-- DOM order is the mobile layout: it follows the relations; at 900px
		     the grid areas drop it under the relations, in the main column. -->
		<div class="comments">
			<CommentPanel
				taskId={task.id}
				user={data.user}
				{canEdit}
				onannounce={(m) => (liveMsg = m)}
				onnotice={(m) => (notice = m)}
				onrefresh={refreshTaskNow}
				ondirty={(d) => (commentDirty = d)}
				discardNonce={commentDiscardNonce}
			/>
		</div>
	</div>

	{#if editing}
		<div class="edit-actions">
			{#if saveError}
				<div class="save-error">
					<FormAlert bind:ref={alertEl}>{saveError}</FormAlert>
					{#if saveError404}
						<Button variant="ghost" href="/tasks">Back to tasks</Button>
					{/if}
				</div>
			{/if}
			<div class="edit-buttons">
				<Button variant="secondary" disabled={saving} onclick={cancelEdit}>Cancel</Button>
				<!-- Also while a picker request is in flight: the fresh GET must
				     not race an unlanded PATCH for the status it sends. -->
				<Button variant="primary" disabled={saving || pickerPending} onclick={save}>Save</Button>
			</div>
		</div>
	{/if}
{/if}

<!-- Discard confirm: dirty Cancel and a vetoed in-app navigation share it. -->
<ConfirmDialog
	open={discardOpen}
	title="Discard your changes?"
	message="What you've changed will be lost."
	confirmLabel="Discard"
	onConfirm={confirmDiscard}
	onClose={() => {
		discardOpen = false;
		pendingNav = null;
	}}
/>

<!-- The blocked-move confirm for the status picker (the board's wording). -->
<ConfirmDialog
	open={pendingStatusMove !== null}
	title={pendingStatusMove ? blockedMoveConfirm(task?.title ?? '', pendingStatusMove).title : ''}
	message={pendingStatusMove ? blockedMoveConfirm(task?.title ?? '', pendingStatusMove).message : ''}
	confirmLabel="Move anyway"
	onConfirm={confirmStatusMove}
	onClose={() => {
		pendingStatusMove = null;
		// The pick already moved the bound value before the confirm opened; a
		// cancelled move must put the trigger back on the server's column.
		if (task) statusValue = task.status;
	}}
/>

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
			grid-template-areas:
				'description details'
				'relations details'
				'comments details';
		}

		.description-panel {
			grid-area: description;
		}

		.relations {
			grid-area: relations;
		}

		.comments {
			grid-area: comments;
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

	/* Underlined even at rest: in a details row this is a link in running
	   text, and the underline is what says so (the relations panel's
	   treatment). */
	.milestone-link {
		text-decoration: underline;
		text-decoration-color: color-mix(in oklch, var(--minerva-fg) 40%, transparent);
		text-underline-offset: 3px;
		overflow-wrap: anywhere;
	}

	.milestone-link:hover {
		text-decoration-color: var(--minerva-fg);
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

	/* Neutral on purpose: icon plus text, no status hue (4.1). */
	.badge {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: 12.5px;
		color: var(--minerva-fg-muted);
	}

	/* Picker loading/retry states in the details rows (the AddTaskPanel
	   pattern, tokens only). */
	.pickers-note {
		margin: 0;
		font-size: 14px;
		color: var(--minerva-fg-muted);
	}

	.pickers-error {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--minerva-space-3);
	}

	.row-error {
		margin: 6px 0 0;
		font-size: 13px;
		color: var(--minerva-error-text);
	}

	.edit-form {
		display: grid;
		gap: var(--minerva-space-4);
		margin-top: var(--minerva-space-3);
	}

	/* The clear action row under the panels while editing. */
	.edit-actions {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		flex-wrap: wrap;
		gap: var(--minerva-space-3);
		margin-top: var(--minerva-space-4);
	}

	.save-error {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: var(--minerva-space-3);
		margin-right: auto;
	}

	.edit-buttons {
		display: flex;
		gap: 10px;
	}

	.notices {
		margin-bottom: var(--minerva-space-4);
	}
</style>
