<script lang="ts">
	import { tick } from 'svelte';
	import SidePanel from '../ui/SidePanel.svelte';
	import ConfirmDialog from '../ui/ConfirmDialog.svelte';
	import Field from '../ui/Field.svelte';
	import Select from '../ui/Select.svelte';
	import Button from '../ui/Button.svelte';
	import FormAlert from '../ui/FormAlert.svelte';
	import { apiRequest, type ApiErr } from '$lib/api';
	import type { Milestone, PersonSummary, Task, TaskStatus } from '$lib/server/api';

	// Roadmap 4.6: the create-task form in a SidePanel. The server validates
	// title (non-blank) and assignee (existing active account); everything else
	// is optional. The client mirrors those rules plus a title length cap so a
	// bad submit never leaves the panel.
	let {
		open = $bindable(false),
		onCreated
	}: {
		open?: boolean;
		onCreated: (task: Task) => void;
	} = $props();

	const TITLE_MAX = 200;

	// Optional fields use '' for "none" and become null on submit.
	let title = $state('');
	let description = $state('');
	let targetDate = $state('');
	let milestoneId = $state('');
	let assigneeId = $state('');
	let status = $state<TaskStatus>('backlog');

	let titleError = $state<string | null>(null);
	let dateError = $state<string | null>(null);
	let formError = $state<string | null>(null);
	let submitting = $state(false);
	let discardOpen = $state(false);
	let alertEl: HTMLDivElement | null = $state(null);

	// Picker data, fetched lazily on first open. shortcut: only the first 200
	// milestones are offered (the API page cap) — a searchable Combobox over
	// /api/milestones?q= is the upgrade when that stops being enough.
	let milestones = $state<Milestone[]>([]);
	let people = $state<PersonSummary[]>([]);
	let pickersLoaded = $state(false);
	let pickersBusy = $state(false);
	let pickersError = $state<string | null>(null);

	const STATUS_OPTIONS: { value: TaskStatus; label: string }[] = [
		{ value: 'backlog', label: 'Backlog' },
		{ value: 'to_do', label: 'To do' },
		{ value: 'in_progress', label: 'In progress' },
		{ value: 'done', label: 'Done' }
	];

	const milestoneOptions = $derived([
		{ value: '', label: 'No milestone' },
		...milestones.map((m) => ({ value: m.id, label: m.title }))
	]);

	const assigneeOptions = $derived([
		{ value: '', label: 'Unassigned' },
		...people.map((p) => ({ value: p.id, label: p.display_name }))
	]);

	const dirty = $derived(
		title.trim() !== '' ||
			description.trim() !== '' ||
			targetDate !== '' ||
			milestoneId !== '' ||
			assigneeId !== '' ||
			status !== 'backlog'
	);

	function resetForm() {
		title = '';
		description = '';
		targetDate = '';
		milestoneId = '';
		assigneeId = '';
		status = 'backlog';
		titleError = null;
		dateError = null;
		formError = null;
	}

	// Form state resets whenever the panel closes — clean close, confirmed
	// discard and successful submit all funnel through open=false.
	$effect(() => {
		if (!open) resetForm();
	});

	async function loadPickers() {
		pickersBusy = true;
		pickersError = null;
		const [mRes, pRes] = await Promise.all([
			apiRequest<{ items: Milestone[] }>('GET', '/api/milestones?limit=200'),
			apiRequest<PersonSummary[]>('GET', '/api/people')
		]);
		pickersBusy = false;
		if (mRes.ok && pRes.ok) {
			milestones = mRes.data.items;
			people = pRes.data;
			pickersLoaded = true;
		} else {
			pickersError = "Couldn't load the milestone and people lists.";
		}
	}

	$effect(() => {
		if (open && !pickersLoaded && !pickersBusy && !pickersError) loadPickers();
	});

	function validate(): boolean {
		titleError = null;
		dateError = null;
		let ok = true;
		const t = title.trim();
		if (t === '') {
			titleError = 'Give the task a title.';
			ok = false;
		} else if (t.length > TITLE_MAX) {
			titleError = `Keep the title under ${TITLE_MAX} characters.`;
			ok = false;
		}
		if (targetDate !== '' && Number.isNaN(Date.parse(targetDate))) {
			dateError = "That's not a valid date.";
			ok = false;
		}
		return ok;
	}

	async function submit() {
		if (submitting) return;
		formError = null;
		if (!validate()) {
			if (titleError) document.getElementById('add-task-title')?.focus();
			else if (dateError) document.getElementById('add-task-due')?.focus();
			return;
		}
		submitting = true;
		const res = await apiRequest<Task>('POST', '/api/tasks', {
			title: title.trim(),
			status,
			description: description.trim() === '' ? null : description,
			milestone_id: milestoneId === '' ? null : milestoneId,
			target_date: targetDate === '' ? null : targetDate,
			assignee_id: assigneeId === '' ? null : assigneeId
		});
		submitting = false;
		if (res.ok) {
			onCreated(res.data);
			open = false;
		} else {
			formError = createErrorMessage(res);
			await tick();
			alertEl?.focus();
		}
	}

	function createErrorMessage(err: ApiErr): string {
		if (err.status === 0) return "We couldn't reach the server. Check your connection and try again.";
		if (err.status === 400) {
			// A stale milestone_id trips the FK, which the server reports with a
			// raw constraint detail — swap in plain wording.
			if (err.code === 'invalid_reference') return 'That milestone no longer exists.';
			return err.message || 'Something went wrong adding the task. Please try again.';
		}
		if (err.status === 403) return "You don't have permission to add tasks.";
		if (err.status === 404) return 'That person no longer exists.';
		if (err.status === 409) return 'That person has been deactivated.';
		if (err.status === 429) {
			const mins = err.retryAfter ? Math.max(1, Math.ceil(err.retryAfter / 60)) : null;
			return mins !== null
				? `Too many attempts. Try again in ${mins} minute${mins > 1 ? 's' : ''}.`
				: 'Too many requests. Please wait a moment and try again.';
		}
		return 'Something went wrong adding the task. Please try again.';
	}

	// Every close attempt (Escape, overlay click, the header button) funnels
	// through SidePanel's onClose. A dirty form vetoes the close by returning
	// false and raises the discard confirm instead.
	function attemptClose(): boolean | void {
		if (dirty) {
			discardOpen = true;
			return false;
		}
	}

	function cancel() {
		if (dirty) discardOpen = true;
		else open = false;
	}

	function confirmDiscard() {
		discardOpen = false;
		open = false;
	}
</script>

<SidePanel
	bind:open
	title="Add task"
	description="It lands in the column you pick, in the board's usual order."
	busy={submitting}
	onClose={attemptClose}
>
	{#if pickersBusy}
		<p class="pickers-note">Loading milestones and people…</p>
	{:else if pickersError}
		<div class="pickers-error">
			<FormAlert>{pickersError}</FormAlert>
			<Button variant="secondary" onclick={loadPickers}>Try again</Button>
		</div>
	{/if}

	<form novalidate onsubmit={(e) => { e.preventDefault(); submit(); }}>
		<Field
			id="add-task-title"
			label="Title"
			bind:value={title}
			placeholder="What needs doing?"
			error={titleError ?? undefined}
			disabled={submitting}
		/>
		<div class="pick">
			<label for="add-task-milestone">Milestone</label>
			<Select
				id="add-task-milestone"
				bind:value={milestoneId}
				options={milestoneOptions}
				disabled={submitting || !pickersLoaded}
			/>
		</div>
		<Field
			id="add-task-due"
			label="Due date"
			type="date"
			bind:value={targetDate}
			error={dateError ?? undefined}
			disabled={submitting}
		/>
		<div class="pick">
			<label for="add-task-assignee">Assigned to</label>
			<Select
				id="add-task-assignee"
				bind:value={assigneeId}
				options={assigneeOptions}
				disabled={submitting || !pickersLoaded}
			/>
		</div>
		<div class="pick">
			<label for="add-task-status">Status</label>
			<Select id="add-task-status" bind:value={status} options={STATUS_OPTIONS} disabled={submitting} />
		</div>
		<Field
			id="add-task-description"
			label="Description"
			input="textarea"
			rows={4}
			bind:value={description}
			placeholder="Optional details."
			disabled={submitting}
		/>
	</form>

	{#if formError}
		<FormAlert bind:ref={alertEl}>{formError}</FormAlert>
	{/if}

	{#snippet footer()}
		<Button variant="secondary" disabled={submitting} onclick={cancel}>Cancel</Button>
		<Button variant="primary" disabled={submitting} onclick={submit}>Add task</Button>
	{/snippet}
</SidePanel>

<!-- Rendered after the SidePanel so its portal sits above the panel's; while
     it is open, Bits UI's top-most-layer gating keeps Escape and overlay clicks
     from also closing the panel behind it. -->
<ConfirmDialog
	open={discardOpen}
	title="Discard this task?"
	message="What you've typed will be lost."
	confirmLabel="Discard"
	onConfirm={confirmDiscard}
	onClose={() => (discardOpen = false)}
/>

<style>
	/* Same label treatment as Field's and the admin screens' .role-field. */
	.pick {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}

	.pick > label {
		font-size: 13px;
		font-weight: 500;
		color: var(--minerva-fg-muted);
	}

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
</style>
