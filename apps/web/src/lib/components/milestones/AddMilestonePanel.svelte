<script lang="ts">
	import { tick } from 'svelte';
	import SidePanel from '../ui/SidePanel.svelte';
	import ConfirmDialog from '../ui/ConfirmDialog.svelte';
	import Field from '../ui/Field.svelte';
	import Select from '../ui/Select.svelte';
	import Button from '../ui/Button.svelte';
	import FormAlert from '../ui/FormAlert.svelte';
	import { apiRequest } from '$lib/api';
	import type { Milestone, PersonSummary } from '$lib/server/api';
	import { dateValidationError } from '$lib/task-form';
	import { milestoneTitleValidationError, milestoneCreateErrorMessage } from '$lib/milestone-form';

	// Roadmap 4.7 step 1: the milestone create form in a SidePanel, modelled on
	// board/AddTaskPanel. There is no status field — the server computes it
	// (D19) and the create response already carries the recomputed value, so a
	// past target date arrives Off Track.
	let {
		open = $bindable(false),
		onCreated
	}: {
		open?: boolean;
		onCreated: (milestone: Milestone) => void;
	} = $props();

	// Optional fields use '' for "none" and become null on submit.
	let title = $state('');
	let description = $state('');
	let targetDate = $state('');
	let ownerId = $state('');

	let titleError = $state<string | null>(null);
	let dateError = $state<string | null>(null);
	let formError = $state<string | null>(null);
	let submitting = $state(false);
	let discardOpen = $state(false);
	let alertEl: HTMLDivElement | null = $state(null);

	let people = $state<PersonSummary[]>([]);
	let peopleLoaded = $state(false);
	let peopleBusy = $state(false);
	let peopleError = $state<string | null>(null);

	const ownerOptions = $derived([
		{ value: '', label: 'No owner' },
		...people.map((p) => ({ value: p.id, label: p.display_name }))
	]);

	const dirty = $derived(
		title.trim() !== '' || description.trim() !== '' || targetDate !== '' || ownerId !== ''
	);

	function resetForm() {
		title = '';
		description = '';
		targetDate = '';
		ownerId = '';
		titleError = null;
		dateError = null;
		formError = null;
	}

	// Form state resets whenever the panel closes — clean close, confirmed
	// discard and successful submit all funnel through open=false.
	$effect(() => {
		if (!open) resetForm();
	});

	async function loadPeople() {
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

	$effect(() => {
		if (open && !peopleLoaded && !peopleBusy && !peopleError) loadPeople();
	});

	function validate(): boolean {
		titleError = milestoneTitleValidationError(title);
		dateError = dateValidationError(targetDate);
		return !titleError && !dateError;
	}

	async function submit() {
		if (submitting) return;
		formError = null;
		if (!validate()) {
			if (titleError) document.getElementById('add-milestone-title')?.focus();
			else if (dateError) document.getElementById('add-milestone-date')?.focus();
			return;
		}
		submitting = true;
		const res = await apiRequest<Milestone>('POST', '/api/milestones', {
			title: title.trim(),
			description: description.trim() === '' ? null : description,
			target_date: targetDate === '' ? null : targetDate,
			owner_id: ownerId === '' ? null : ownerId
		});
		submitting = false;
		if (res.ok) {
			onCreated(res.data);
			open = false;
		} else {
			formError = milestoneCreateErrorMessage(res);
			await tick();
			alertEl?.focus();
		}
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
	title="Add milestone"
	description="Its status is computed — from its tasks and its target date."
	busy={submitting}
	onClose={attemptClose}
>
	{#if peopleBusy}
		<p class="pickers-note">Loading people…</p>
	{:else if peopleError}
		<div class="pickers-error">
			<FormAlert>{peopleError}</FormAlert>
			<Button variant="secondary" onclick={loadPeople}>Try again</Button>
		</div>
	{/if}

	<form novalidate onsubmit={(e) => { e.preventDefault(); submit(); }}>
		<Field
			id="add-milestone-title"
			label="Title"
			bind:value={title}
			placeholder="Name the milestone."
			error={titleError ?? undefined}
			disabled={submitting}
			onkeydown={(e: KeyboardEvent) => {
				// With the date input this form has two fields that block
				// implicit submission, so Enter must submit explicitly.
				if (e.key === 'Enter') {
					e.preventDefault();
					submit();
				}
			}}
		/>
		<Field
			id="add-milestone-description"
			label="Description"
			input="textarea"
			rows={4}
			bind:value={description}
			placeholder="Optional details."
			disabled={submitting}
		/>
		<Field
			id="add-milestone-date"
			label="Target date"
			type="date"
			hint="Leave blank if there's no deadline."
			bind:value={targetDate}
			error={dateError ?? undefined}
			disabled={submitting}
		/>
		<div class="pick">
			<label for="add-milestone-owner">Owner</label>
			<Select
				id="add-milestone-owner"
				bind:value={ownerId}
				options={ownerOptions}
				disabled={submitting || !peopleLoaded}
			/>
		</div>
	</form>

	{#if formError}
		<FormAlert bind:ref={alertEl}>{formError}</FormAlert>
	{/if}

	{#snippet footer()}
		<Button variant="secondary" disabled={submitting} onclick={cancel}>Cancel</Button>
		<Button variant="primary" disabled={submitting} onclick={submit}>Add milestone</Button>
	{/snippet}
</SidePanel>

<!-- Rendered after the SidePanel so its portal sits above the panel's; while
     it is open, Bits UI's top-most-layer gating keeps Escape and overlay clicks
     from also closing the panel behind it. -->
<ConfirmDialog
	open={discardOpen}
	title="Discard this milestone?"
	message="What you've typed will be lost."
	confirmLabel="Discard"
	onConfirm={confirmDiscard}
	onClose={() => (discardOpen = false)}
/>

<style>
	/* Same label treatment as Field's and AddTaskPanel's .pick. */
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
