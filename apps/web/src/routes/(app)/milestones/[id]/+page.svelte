<script lang="ts">
	import { beforeNavigate, goto } from '$app/navigation';
	import { tick } from 'svelte';
	import PageHeader from '#lib/components/ui/PageHeader.svelte';
	import Button from '#lib/components/ui/Button.svelte';
	import PageSkeleton from '#lib/components/ui/PageSkeleton.svelte';
	import ErrorState from '#lib/components/states/ErrorState.svelte';
	import StatusMark from '#lib/components/ui/StatusMark.svelte';
	import HoldMark from '#lib/components/ui/HoldMark.svelte';
	import Field from '#lib/components/ui/Field.svelte';
	import Input from '#lib/components/ui/Input.svelte';
	import Select from '#lib/components/ui/Select.svelte';
	import FormAlert from '#lib/components/ui/FormAlert.svelte';
	import ConfirmDialog from '#lib/components/ui/ConfirmDialog.svelte';
	import StatusOverrideControl from '#lib/components/ui/StatusOverrideControl.svelte';
	import LinkedTasksPanel from '#lib/components/milestones/LinkedTasksPanel.svelte';
	import LinkedGoalsPanel from '#lib/components/milestones/LinkedGoalsPanel.svelte';
	import { apiRequest } from '#lib/api';
	import type { GoalPage, Milestone, PersonSummary } from '#lib/server/api';
	import { statusLabel } from '#lib/status';
	import { fmtDate, fmtStamp, personLabel } from '#lib/format';
	import { dateValidationError } from '#lib/task-form';
	import {
		milestoneTitleValidationError,
		milestoneSaveErrorMessage,
		milestoneOwnerErrorMessage,
		milestoneDeleteErrorMessage
	} from '#lib/milestone-form';
	import { can } from '#lib/permissions';
	import type { PageProps } from './$types';

	// Roadmap 4.3 step 2: the milestone detail page; roadmap 4.7 step 2 adds
	// editing for edit roles — title / description / target date through PUT,
	// and the owner as an immediate-save picker on its dedicated routes (D17);
	// step 3 adds delete: a ConfirmDialog at the foot of the Details panel
	// over DELETE /api/milestones/{id}. Verified behaviour (migrations + live):
	// tasks.milestone_id is SET NULL (tasks survive unlinked), goal links and
	// progress history cascade, and the server recomputes the linked goals'
	// rollups after the delete. The task detail page is the pattern: browser
	// fetch with a generation counter, panels that fail only inside themselves,
	// dirty-form navigation veto. Read-only users get exactly the 4.3 page — no
	// can(), nothing in the DOM. There is no status field in the edit form: the
	// server computes it (D19); the manual override is the shared
	// StatusOverrideControl in the Details Status row (roadmap 4.4 step 3),
	// hidden while editing like Delete so a dirty form never races it.
	let { data, params }: PageProps = $props();
	const canEdit = $derived(can(data.user.role, 'edit'));

	let loading = $state(true);
	let notFound = $state(false);
	let loadError = $state(false);
	let milestone = $state<Milestone | null>(null);

	// A plain counter (not $state): it only drops stale responses when the id
	// changes mid-flight (the task detail's generation-counter idea).
	let gen = 0;

	// --- Edit mode: title, description, target date (PUT) ---
	let editing = $state(false);
	let formTitle = $state('');
	let formDescription = $state('');
	let formTargetDate = $state(''); // '' = no target date
	let titleError = $state<string | null>(null);
	let dateError = $state<string | null>(null);
	let saveError = $state<string | null>(null);
	let saveError404 = $state(false);
	let saving = $state(false);
	let alertEl: HTMLDivElement | null = $state(null);

	// --- Owner picker (immediate save on its own endpoints) ---
	let ownerValue = $state(''); // '' = no owner
	let pickerPending = $state(false); // one owner request in flight at a time
	let notice = $state<string | null>(null); // under-header failure region
	let liveMsg = $state('');
	let discardOpen = $state(false);
	// An in-app navigation the dirty form vetoed; Discard continues it. A plain
	// let — only confirmDiscard reads it, nothing rendered depends on it.
	let pendingNav: string | null = null;

	// People for the owner picker (active only), fetched on mount for edit
	// roles — the picker is usable in view mode, before any edit.
	let people = $state<PersonSummary[]>([]);
	let peopleLoaded = $state(false);
	let peopleBusy = $state(false);
	let peopleError = $state<string | null>(null);

	// Bumped after a successful save: a target-date change can move this
	// milestone's status and therefore its goals' rollups, so the goals panel
	// re-reads silently. The status-override control reuses the same nonce — a
	// manual milestone status moves the rollups too (D19).
	let goalsNonce = $state(0);

	// The status-override control's one-request-in-flight flag (bindable out);
	// the owner picker and Edit hold while it runs, and it holds them.
	let overrideBusy = $state(false);

	// --- delete (ConfirmDialog at the Details foot) ---
	let deleteOpen = $state(false);
	let deleting = $state(false);
	let deleteError = $state<string | null>(null);
	// null = not read yet (or the read failed) -> wording without the number.
	let deleteGoalCount = $state<number | null>(null);

	const ownerOptions = $derived.by(() => {
		const opts = [
			{ value: '', label: 'No owner' },
			...people.map((p) => ({ value: p.id, label: p.display_name }))
		];
		// A deactivated current owner is not in /api/people — keep it shown
		// (and clearable) under its deactivated label.
		const cur = milestone?.owner;
		if (cur && !opts.some((o) => o.value === cur.id)) {
			opts.push({ value: cur.id, label: personLabel(cur) });
		}
		return opts;
	});

	const dirty = $derived(
		!!milestone &&
			(formTitle.trim() !== milestone.title ||
				formDescription !== (milestone.description ?? '') ||
				formTargetDate !== (milestone.target_date ?? ''))
	);

	// Consequences taken from the verified FK behaviour (see the header):
	// tasks survive unlinked, goal links cascade, progress history cascades.
	const deleteMessage = $derived.by(() => {
		const n = milestone?.task_counts.total ?? 0;
		const parts: string[] = [];
		if (n > 0)
			parts.push(`${n} task${n === 1 ? '' : 's'} will stay but no longer belong to a milestone.`);
		if (deleteGoalCount === null) parts.push('It will be unlinked from any goals.');
		else if (deleteGoalCount > 0)
			parts.push(`It will be unlinked from ${deleteGoalCount} goal${deleteGoalCount === 1 ? '' : 's'}.`);
		parts.push("Its progress history is deleted too. This can't be undone.");
		return parts.join(' ');
	});

	$effect(() => {
		load(params.id);
	});

	// The owner picker is usable in view mode, so its data loads on mount.
	// All four flags guard: a failed fetch must not re-trigger forever (the
	// AddTaskPanel pattern).
	$effect(() => {
		if (canEdit && !peopleLoaded && !peopleBusy && !peopleError) loadPeople();
	});

	function syncOwner() {
		ownerValue = milestone?.owner?.id ?? '';
	}

	async function load(id: string) {
		exitEdit(); // a new id (or retry) discards any in-flight edit, no confirm
		const g = ++gen;
		loading = true;
		notFound = false;
		loadError = false;
		milestone = null;

		const res = await apiRequest<Milestone>('GET', `/api/milestones/${id}`);
		if (g !== gen) return;

		if (res.ok) {
			milestone = res.data;
			syncOwner();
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

	// --- edit mode ---

	function enterEdit() {
		if (!milestone || editing) return;
		formTitle = milestone.title;
		formDescription = milestone.description ?? '';
		formTargetDate = milestone.target_date ?? '';
		titleError = null;
		dateError = null;
		saveError = null;
		saveError404 = false;
		notice = null;
		editing = true;
		void tick().then(() => document.getElementById('milestone-title')?.focus());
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

	async function save() {
		if (saving || !milestone) return;
		saveError = null;
		saveError404 = false;
		titleError = milestoneTitleValidationError(formTitle);
		dateError = dateValidationError(formTargetDate);
		if (titleError) {
			document.getElementById('milestone-title')?.focus();
			return;
		}
		if (dateError) {
			document.getElementById('milestone-target')?.focus();
			return;
		}
		saving = true;
		// No fresh GET before the PUT (unlike the task detail): MilestoneRequest
		// carries exactly the three fields this form edits — status is computed
		// by the server (D19), the owner has its own routes (D17), and omitted
		// description/target_date read as null (cleared) — so a stale page
		// cannot revert through this form anything it did not display as
		// editable. The response is the row after the server recomputed status.
		const res = await apiRequest<Milestone>('PUT', `/api/milestones/${milestone.id}`, {
			title: formTitle.trim(),
			description: formDescription.trim() === '' ? null : formDescription,
			target_date: formTargetDate === '' ? null : formTargetDate
		});
		saving = false;
		if (res.ok) {
			milestone = res.data;
			// The PUT response carries the owner as it stands NOW (the spread
			// carries it through): re-sync so a concurrent owner change made
			// after page load cannot leave the picker showing a stale value.
			syncOwner();
			exitEdit();
			notice = null;
			liveMsg = 'Saved.';
			goalsNonce += 1; // the rollups may have moved with the status
			await tick();
			document.getElementById('milestone-edit-btn')?.focus();
		} else {
			saveError404 = res.status === 404;
			saveError = milestoneSaveErrorMessage(res);
			await tick();
			alertEl?.focus();
		}
	}

	function cancelEdit() {
		if (dirty) discardOpen = true;
		else exitEdit();
	}

	// In-app navigation away from a dirty form is vetoed and parked; Discard
	// continues it. While saving, navigation is refused outright. No
	// beforeunload on purpose — a full reload just drops the draft.
	beforeNavigate((nav) => {
		if (saving) {
			nav.cancel();
			return;
		}
		if (!editing || !dirty) return;
		nav.cancel();
		pendingNav = nav.to ? nav.to.url.toString() : null;
		discardOpen = true;
	});

	function confirmDiscard() {
		const dest = pendingNav;
		exitEdit();
		if (dest) void goto(dest);
	}

	// --- owner picker: PUT / DELETE, exact rollback on failure ---

	async function onOwnerPick(v: string) {
		const m = milestone;
		if (!m || pickerPending || saving || overrideBusy) return;
		if (v === (m.owner?.id ?? '')) return;
		pickerPending = true;
		notice = null;
		// ownerValue is already v (the pick set it); roll back on failure.

		const res =
			v === ''
				? await apiRequest<Milestone>('DELETE', `/api/milestones/${m.id}/owner`)
				: await apiRequest<Milestone>('PUT', `/api/milestones/${m.id}/owner`, {
						owner_id: v
					});
		pickerPending = false;

		if (res.ok) {
			milestone = res.data;
			syncOwner();
			liveMsg = v === '' ? 'Owner cleared.' : `Owner set to ${res.data.owner?.display_name ?? 'that person'}.`;
		} else if (res.status === 404 && res.code !== 'user_not_found') {
			// The milestone itself is gone.
			ownerValue = m.owner?.id ?? '';
			milestone = null;
			loading = false;
			notFound = true;
			exitEdit();
		} else {
			ownerValue = m.owner?.id ?? ''; // exact rollback
			// The picked person vanished or was deactivated underneath us —
			// refresh the list so the stale option disappears.
			if (res.status === 404 || res.status === 409) void refreshPeople();
			notice = milestoneOwnerErrorMessage(res);
		}
	}

	// --- delete ---

	function openDelete() {
		if (!milestone || deleting) return;
		deleteError = null;
		deleteGoalCount = null;
		deleteOpen = true;
		// The goal count for the wording is read fresh on open; a failed read
		// leaves the no-number sentence in place.
		void apiRequest<GoalPage>('GET', `/api/milestones/${milestone.id}/goals?limit=1`).then((res) => {
			if (res.ok) deleteGoalCount = res.data.total;
		});
	}

	async function confirmDelete() {
		const m = milestone;
		if (!m || deleting) return;
		deleting = true;
		deleteError = null;
		const res = await apiRequest<void>('DELETE', `/api/milestones/${m.id}`);
		deleting = false;
		if (res.ok) {
			deleteOpen = false;
			await goto('/milestones', { state: { milestoneFlash: `Deleted "${m.title}".` } });
		} else if (res.status === 404) {
			// Already gone (deleted elsewhere): same landing, honest wording.
			deleteOpen = false;
			await goto('/milestones', { state: { milestoneFlash: 'That milestone no longer exists.' } });
		} else {
			deleteError = milestoneDeleteErrorMessage(res);
		}
	}
</script>

{#snippet backToMilestones()}
	<Button variant="ghost" href="/milestones">← Milestones</Button>
{/snippet}

{#snippet editAction()}
	<!-- Held while a status-override request is in flight (one writer at a
	     time) — the same rule the picker follows below. -->
	<Button id="milestone-edit-btn" variant="secondary" disabled={overrideBusy} onclick={enterEdit}>Edit</Button>
{/snippet}

<PageHeader
	title={milestone ? milestone.title : 'Milestone'}
	secondary={backToMilestones}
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
						{#if canEdit && !editing}
							<!-- Hidden while editing (like Delete): the override form and
							     the edit form must never be in flight together. -->
							<StatusOverrideControl
								kind="milestone"
								id={milestone.id}
								status={milestone.status}
								statusSource={milestone.status_source}
								automaticStatus={milestone.automatic_status}
								title={milestone.title}
								disabled={saving || pickerPending}
								bind:busy={overrideBusy}
								onchange={(m) => {
									milestone = m as Milestone;
									// The response carries the owner as it stands now; keep
									// the picker in step (the save's rule).
									syncOwner();
									// A manual status moves this milestone's effective status
									// and therefore its goals' rollups (D19): the panel
									// re-reads silently through the existing nonce.
									goalsNonce += 1;
								}}
								onmissing={() => {
									milestone = null;
									notFound = true;
									exitEdit();
								}}
							/>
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
						{#if editing}
							<Input
								id="milestone-target"
								type="date"
								bind:value={formTargetDate}
								disabled={saving}
								aria-label="Target date"
								aria-invalid={dateError ? true : undefined}
								aria-describedby={dateError ? 'milestone-target-error' : undefined}
							/>
							{#if dateError}
								<p class="row-error" id="milestone-target-error">{dateError}</p>
							{/if}
						{:else if milestone.target_date}
							<span class="fig">{fmtDate(milestone.target_date)}</span>
						{:else}
							<span class="none">No target date</span>
						{/if}
					</dd>
				</div>
				<div class="row">
					<dt>Owner</dt>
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
									id="milestone-owner"
									bind:value={ownerValue}
									options={ownerOptions}
									disabled={pickerPending || saving || overrideBusy}
									onchange={onOwnerPick}
								/>
							{/if}
						{:else if milestone.owner}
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
			{#if canEdit && !editing}
				<!-- Deliberately at the panel foot, far from Edit/Save. Hidden
				     while editing: a dirty form would veto the post-delete
				     navigation, and a half-edited milestone should not be
				     deleted mid-edit anyway. -->
				<div class="delete-zone">
					<Button id="milestone-delete-btn" variant="secondary" disabled={deleting} onclick={openDelete}>
						Delete milestone
					</Button>
				</div>
			{/if}
		</aside>

		<section class="panel description-panel" aria-labelledby="milestone-description-heading">
			<h2 id="milestone-description-heading">{editing ? 'Edit milestone' : 'Description'}</h2>
			{#if editing}
				<div class="edit-form">
					<Field
						id="milestone-title"
						label="Title"
						bind:value={formTitle}
						error={titleError ?? undefined}
						disabled={saving}
					/>
					<Field
						id="milestone-description"
						label="Description"
						input="textarea"
						rows={4}
						bind:value={formDescription}
						placeholder="Optional details."
						disabled={saving}
					/>
				</div>
			{:else if milestone.description}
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
			<LinkedGoalsPanel milestoneId={milestone.id} refreshNonce={goalsNonce} />
		</div>
	</div>

	{#if editing}
		<div class="edit-actions">
			{#if saveError}
				<div class="save-error">
					<FormAlert bind:ref={alertEl}>{saveError}</FormAlert>
					{#if saveError404}
						<Button variant="ghost" href="/milestones">Back to milestones</Button>
					{/if}
				</div>
			{/if}
			<div class="edit-buttons">
				<Button variant="secondary" disabled={saving} onclick={cancelEdit}>Cancel</Button>
				<!-- Also while an owner request is in flight: the PUT carries the
				     fields, not the owner, but a half-landed pick is a confusing
				     thing to save next to (the task detail's rule). -->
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

<!-- Delete confirm: consequences stated from the verified FK behaviour; the
     dialog refuses close while the DELETE is in flight and shows failures in
     its error slot. -->
<ConfirmDialog
	open={deleteOpen}
	title="Delete this milestone?"
	message={deleteMessage}
	confirmLabel="Delete"
	busy={deleting}
	error={deleteError}
	onConfirm={confirmDelete}
	onClose={() => {
		deleteOpen = false;
		deleteError = null;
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

	/* Panel-footer separator so the destructive action sits apart from the
	   detail rows and from Edit/Save (a full-width hairline divider). */
	.delete-zone {
		margin-top: var(--minerva-space-5);
		padding-top: var(--minerva-space-4);
		border-top: var(--minerva-border-w) solid var(--minerva-border);
	}
</style>
