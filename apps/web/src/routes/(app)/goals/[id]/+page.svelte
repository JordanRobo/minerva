<script lang="ts">
	import { beforeNavigate, goto } from '$app/navigation';
	import { tick } from 'svelte';
	import PageHeader from '#lib/components/ui/PageHeader.svelte';
	import Button from '#lib/components/ui/Button.svelte';
	import PageSkeleton from '#lib/components/ui/PageSkeleton.svelte';
	import ErrorState from '#lib/components/states/ErrorState.svelte';
	import StatusMark from '#lib/components/ui/StatusMark.svelte';
	import HoldMark from '#lib/components/ui/HoldMark.svelte';
	import Avatar from '#lib/components/ui/Avatar.svelte';
	import Field from '#lib/components/ui/Field.svelte';
	import Input from '#lib/components/ui/Input.svelte';
	import Select from '#lib/components/ui/Select.svelte';
	import FormAlert from '#lib/components/ui/FormAlert.svelte';
	import ConfirmDialog from '#lib/components/ui/ConfirmDialog.svelte';
	import StatusOverrideControl from '#lib/components/ui/StatusOverrideControl.svelte';
	import LinkedMilestonesPanel from '#lib/components/goals/LinkedMilestonesPanel.svelte';
	import { apiRequest } from '#lib/api';
	import type { Goal, MilestonePage, PersonSummary } from '#lib/server/api';
	import { statusLabel } from '#lib/status';
	import { fmtDate, fmtStamp, personLabel } from '#lib/format';
	import { dateValidationError } from '#lib/task-form';
	import {
		goalTitleValidationError,
		goalSaveErrorMessage,
		goalOwnerErrorMessage,
		goalDeleteErrorMessage
	} from '#lib/goal-form';
	import { can } from '#lib/permissions';
	import type { PageProps } from './$types';

	// Roadmap 4.4 step 2: the goal detail page; 4.4 step 4 adds editing for edit
	// roles — title / description / target date through a direct PUT (the request
	// carries exactly those three fields, so no fresh GET protects anything), and
	// the owner as an immediate-save picker on its dedicated routes (D17).
	// Editing never touches the status override and never recomputes status: a
	// goal's rollup depends only on its milestone links (D19). The milestone
	// detail page is the pattern (4.7 step 2): browser fetch with a generation
	// counter, panels that fail only inside themselves, dirty-form navigation
	// veto. Read-only users get exactly the 4.4 step 2 page — nothing editable in
	// the DOM. There is no status field in the edit form (D19); the manual
	// override is the shared StatusOverrideControl on the handset strip above
	// the grid (roadmap 4.4 step 3, restyled per audit B6), hidden while editing
	// so a dirty form never races it.
	// Step 6 adds delete: a ConfirmDialog at the foot of the Details panel whose
	// consequences come from LIVE verification of the database (goal_milestones
	// and progress_snapshots cascade with the goal; the milestones themselves and
	// every other goal's links are untouched — DELETE answers 204, an unknown id
	// 404 not_found). Success lands on /goals with a one-shot flash, mirroring
	// the milestone delete (4.7 step 3).
	let { data, params }: PageProps = $props();
	const canEdit = $derived(can(data.user.role, 'edit'));

	let loading = $state(true);
	let notFound = $state(false);
	let loadError = $state(false);
	let goal = $state<Goal | null>(null);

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

	// The status-override control's one-request-in-flight flag (bindable out);
	// the owner picker and Edit hold while it runs, and it holds them.
	let overrideBusy = $state(false);

	// The linked-milestones panel's one link/unlink request in flight (bindable
	// out, 4.4 step 5): the same one-writer interlock — override, owner picker
	// and Edit hold while it runs, and the panel's controls hold while any of
	// them (or edit mode / a save) runs.
	let linkBusy = $state(false);

	// --- delete (ConfirmDialog at the Details foot, 4.4 step 6) ---
	let deleteOpen = $state(false);
	let deleting = $state(false);
	let deleteError = $state<string | null>(null);
	// null = not read yet (or the read failed) -> wording without the number.
	let deleteMilestoneCount = $state<number | null>(null);

	const ownerOptions = $derived.by(() => {
		const opts = [
			{ value: '', label: 'No owner' },
			...people.map((p) => ({ value: p.id, label: p.display_name }))
		];
		// A deactivated current owner is not in /api/people — keep it shown
		// (and clearable) under its deactivated label.
		const cur = goal?.owner;
		if (cur && !opts.some((o) => o.value === cur.id)) {
			opts.push({ value: cur.id, label: personLabel(cur) });
		}
		return opts;
	});

	const dirty = $derived(
		!!goal &&
			(formTitle.trim() !== goal.title ||
				formDescription !== (goal.description ?? '') ||
				formTargetDate !== (goal.target_date ?? ''))
	);

	// Consequences taken from the verified FK behaviour (see the header): the
	// milestones survive, only the links and the goal's own progress history
	// cascade — the wording must never let "deleted" attach to the milestones.
	const deleteMessage = $derived.by(() => {
		const parts: string[] = [];
		if (deleteMilestoneCount === null)
			parts.push('Any linked milestones will stay but be unlinked from this goal.');
		else if (deleteMilestoneCount > 0)
			parts.push(
				`${deleteMilestoneCount} milestone${deleteMilestoneCount === 1 ? '' : 's'} will stay but no longer be linked to this goal.`
			);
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
		ownerValue = goal?.owner?.id ?? '';
	}

	async function load(id: string) {
		exitEdit(); // a new id (or retry) discards any in-flight edit, no confirm
		const g = ++gen;
		loading = true;
		notFound = false;
		loadError = false;
		goal = null;

		const res = await apiRequest<Goal>('GET', `/api/goals/${id}`);
		if (g !== gen) return;

		if (res.ok) {
			goal = res.data;
			syncOwner();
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
		if (!goal || editing) return;
		formTitle = goal.title;
		formDescription = goal.description ?? '';
		formTargetDate = goal.target_date ?? '';
		titleError = null;
		dateError = null;
		saveError = null;
		saveError404 = false;
		notice = null;
		editing = true;
		void tick().then(() => document.getElementById('goal-title')?.focus());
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
		if (saving || !goal) return;
		saveError = null;
		saveError404 = false;
		titleError = goalTitleValidationError(formTitle);
		dateError = dateValidationError(formTargetDate);
		if (titleError) {
			document.getElementById('goal-title')?.focus();
			return;
		}
		if (dateError) {
			document.getElementById('goal-target')?.focus();
			return;
		}
		saving = true;
		// No fresh GET before the PUT (unlike the task detail): GoalRequest
		// carries exactly the three fields this form edits — status is computed
		// by the server (D19), the owner has its own routes (D17), and omitted
		// description/target_date read as null (cleared) — so a stale page
		// cannot revert through this form anything it did not display as
		// editable.
		const res = await apiRequest<Goal>('PUT', `/api/goals/${goal.id}`, {
			title: formTitle.trim(),
			description: formDescription.trim() === '' ? null : formDescription,
			target_date: formTargetDate === '' ? null : formTargetDate
		});
		saving = false;
		if (res.ok) {
			goal = res.data;
			// The PUT response carries the owner as it stands NOW (the spread
			// carries it through): re-sync so a concurrent owner change made
			// after page load cannot leave the picker showing a stale value.
			syncOwner();
			exitEdit();
			notice = null;
			liveMsg = 'Saved.';
			await tick();
			document.getElementById('goal-edit-btn')?.focus();
		} else {
			saveError404 = res.status === 404;
			saveError = goalSaveErrorMessage(res);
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

	// Silent re-read of this goal after a link or unlink (4.4 step 5): the
	// server recomputed the rollup (D19), so the Status row and the Updated
	// stamp must follow it without a skeleton flash. Shares the page's
	// generation counter with load(). A failed read keeps the displayed goal —
	// the panel already reported its own outcome — and a 404 means the goal is
	// gone.
	async function refreshGoal() {
		const g = ++gen;
		const res = await apiRequest<Goal>('GET', `/api/goals/${params.id}`);
		if (g !== gen) return;
		if (res.ok) {
			goal = res.data;
			syncOwner();
		} else if (res.status === 404 || res.status === 400) {
			goal = null;
			notFound = true;
			exitEdit();
		}
	}

	// --- owner picker: PUT / DELETE, exact rollback on failure ---

	async function onOwnerPick(v: string) {
		const g0 = goal;
		if (!g0 || pickerPending || saving || overrideBusy) return;
		if (v === (g0.owner?.id ?? '')) return;
		pickerPending = true;
		notice = null;
		// ownerValue is already v (the pick set it); roll back on failure.

		const res =
			v === ''
				? await apiRequest<Goal>('DELETE', `/api/goals/${g0.id}/owner`)
				: await apiRequest<Goal>('PUT', `/api/goals/${g0.id}/owner`, {
						owner_id: v
					});
		pickerPending = false;

		if (res.ok) {
			goal = res.data;
			syncOwner();
			liveMsg = v === '' ? 'Owner cleared.' : `Owner set to ${res.data.owner?.display_name ?? 'that person'}.`;
		} else if (res.status === 404 && res.code !== 'user_not_found') {
			// The goal itself is gone.
			ownerValue = g0.owner?.id ?? '';
			goal = null;
			loading = false;
			notFound = true;
			exitEdit();
		} else {
			ownerValue = g0.owner?.id ?? ''; // exact rollback
			// The picked person vanished or was deactivated underneath us —
			// refresh the list so the stale option disappears.
			if (res.status === 404 || res.status === 409) void refreshPeople();
			notice = goalOwnerErrorMessage(res);
		}
	}

	// --- delete ---

	function openDelete() {
		if (!goal || deleting) return;
		deleteError = null;
		deleteMilestoneCount = null;
		deleteOpen = true;
		// The linked-milestone count for the wording is read fresh on open; a
		// failed read leaves the no-number sentence in place.
		void apiRequest<MilestonePage>('GET', `/api/goals/${goal.id}/milestones?limit=1`).then((res) => {
			if (res.ok) deleteMilestoneCount = res.data.total;
		});
	}

	async function confirmDelete() {
		const g0 = goal;
		if (!g0 || deleting) return;
		deleting = true;
		deleteError = null;
		const res = await apiRequest<void>('DELETE', `/api/goals/${g0.id}`);
		deleting = false;
		if (res.ok) {
			deleteOpen = false;
			await goto('/goals', { state: { goalFlash: `Deleted "${g0.title}".` } });
		} else if (res.status === 404) {
			// Already gone (deleted elsewhere): same landing, honest wording.
			deleteOpen = false;
			await goto('/goals', { state: { goalFlash: 'That goal no longer exists.' } });
		} else {
			deleteError = goalDeleteErrorMessage(res);
		}
	}
</script>

{#snippet backToGoals()}
	<Button variant="ghost" href="/goals">← Goals</Button>
{/snippet}

{#snippet editAction()}
	<!-- Held while a status-override or a milestone link/unlink request is in
	     flight (one writer at a time) — the same rule the picker follows below. -->
	<Button
		id="goal-edit-btn"
		variant="secondary"
		disabled={overrideBusy || linkBusy}
		onclick={enterEdit}
	>
		Edit
	</Button>
{/snippet}

<PageHeader
	title={goal ? goal.title : 'Goal'}
	secondary={backToGoals}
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
		title="Goal not found"
		message="That goal doesn't exist any more."
		actions={backToGoals}
	/>
{:else if loadError}
	<!-- A successful retry replaces the goal and clears loadError above (the
	     4.3 fix-forward rule). -->
	<ErrorState level={2} title="Couldn't load this goal" onretry={() => load(params.id)} />
{:else if goal}
	<!-- The handset strip (audit B6): the manual-status explanation and the
	     shared override control, above the grid — the pen wash only ever when
	     the status is actually hand-set. Edit roles always carry the control
	     (hidden while editing, the same one-writer rule as before); Read-only
	     sees the strip only when there is a hold to explain. -->
	{#if goal.status_source === 'manual' || (canEdit && !editing)}
		<div class="handset" class:manual={goal.status_source === 'manual'}>
			{#if goal.status_source === 'manual'}
				<HoldMark />
				<span class="handset-txt">
					Manually set to <b>{statusLabel(goal.status)}</b>
					<span class="computed fig">· computed: {statusLabel(goal.automatic_status)}</span>
				</span>
			{:else}
				<span class="handset-txt">Status is computed from its milestones.</span>
			{/if}
			{#if canEdit && !editing}
				<div class="handset-actions">
					<StatusOverrideControl
						kind="goal"
						id={goal.id}
						status={goal.status}
						statusSource={goal.status_source}
						automaticStatus={goal.automatic_status}
						title={goal.title}
						disabled={saving || pickerPending || linkBusy}
						bind:busy={overrideBusy}
						onchange={(g) => {
							goal = g as Goal;
							// The response carries the owner as it stands now; keep
							// the picker in step (the save's rule).
							syncOwner();
						}}
						onmissing={() => {
							goal = null;
							notFound = true;
							exitEdit();
						}}
					/>
				</div>
			{/if}
		</div>
	{/if}

	<!-- "The fill" (roadmap 3.17, D23): the goal's headline progress, summed
	     over its linked milestones, above the panel grid. -->
	<div class="headline-fill">
		<span class="eyebrow">The fill</span>
		<div class="headline-bar">
			<span
				class="fill fill--head"
				style={`--pct:${goal.percent_complete}%`}
				data-status={goal.status}><span class="fill-bar"></span></span
			><span class="fig headline-fig"
				>{goal.task_counts.done} of {goal.task_counts.total} tasks -
				{goal.percent_complete}%</span
			>
		</div>
	</div>

	<!-- DOM order is the mobile layout (details first, description, milestones);
	     at 900px grid-template-areas places Milestones in the wide main column
	     and Description + Details in the fixed 320px aside (roadmap 4.4 restyle). -->
	<div class="detail">
		<aside class="panel details" aria-labelledby="goal-details-heading">
			<h2 id="goal-details-heading">Details</h2>
			<div class="panel-body">
			<dl>
				<div class="row">
					<dt>Status</dt>
					<dd>
						<span class="status-line">
							<StatusMark status={goal.status} />
							{#if goal.status_source === 'manual'}<HoldMark />{/if}
						</span>
					</dd>
				</div>
				<div class="row">
					<dt>Target date</dt>
					<dd>
						{#if editing}
							<Input
								id="goal-target"
								type="date"
								bind:value={formTargetDate}
								disabled={saving}
								aria-label="Target date"
								aria-invalid={dateError ? true : undefined}
								aria-describedby={dateError ? 'goal-target-error' : undefined}
							/>
							{#if dateError}
								<p class="row-error" id="goal-target-error">{dateError}</p>
							{/if}
						{:else if goal.target_date}
							<span class="fig">{fmtDate(goal.target_date)}</span>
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
								<div class="owner-line">
									{#if goal.owner}<Avatar name={goal.owner.display_name} />{:else}<span class="avatar-spacer" aria-hidden="true"></span>{/if}
									<Select
										id="goal-owner"
										bind:value={ownerValue}
										options={ownerOptions}
										disabled={pickerPending || saving || overrideBusy || linkBusy}
										onchange={onOwnerPick}
									/>
								</div>
							{/if}
						{:else if goal.owner}
							<span class="owner-line"
								><Avatar name={goal.owner.display_name} />{personLabel(goal.owner)}</span
							>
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
			{#if canEdit && !editing}
				<!-- Deliberately at the panel foot, far from Edit/Save and the
				     status control. Hidden while editing: a dirty form would veto
				     the post-delete navigation, and a half-edited goal should not
				     be deleted mid-edit anyway. Held while any other writer on the
				     page is in flight (the shared one-writer interlock). -->
				<div class="delete-zone">
					<Button
						id="goal-delete-btn"
						variant="secondary"
						disabled={deleting || saving || pickerPending || overrideBusy || linkBusy}
						onclick={openDelete}
					>
						Delete goal
					</Button>
				</div>
			{/if}
			</div>
		</aside>

		<section class="panel description-panel" aria-labelledby="goal-description-heading">
			<h2 id="goal-description-heading">{editing ? 'Edit goal' : 'Description'}</h2>
			<div class="panel-body">
			{#if editing}
				<div class="edit-form">
					<Field
						id="goal-title"
						label="Title"
						bind:value={formTitle}
						error={titleError ?? undefined}
						disabled={saving}
					/>
					<Field
						id="goal-description"
						label="Description"
						input="textarea"
						rows={4}
						bind:value={formDescription}
						placeholder="Optional details."
						disabled={saving}
					/>
				</div>
			{:else if goal.description}
				<!-- Plain text with line breaks kept; Svelte escapes it, so it is
				     never rendered as HTML. -->
				<p class="description">{goal.description}</p>
			{:else}
				<p class="none">No description</p>
			{/if}
			</div>
		</section>

		<div class="linked-milestones">
			<LinkedMilestonesPanel
				goalId={goal.id}
				canEdit={canEdit}
				bind:busy={linkBusy}
				disabled={editing || saving || pickerPending || overrideBusy}
				onannounce={(m) => (liveMsg = m)}
				onnotice={(m) => (notice = m)}
				onchanged={refreshGoal}
				onmissing={() => {
					goal = null;
					notFound = true;
					exitEdit();
				}}
			/>
		</div>
	</div>

	{#if editing}
		<div class="edit-actions">
			{#if saveError}
				<div class="save-error">
					<FormAlert bind:ref={alertEl}>{saveError}</FormAlert>
					{#if saveError404}
						<Button variant="ghost" href="/goals">Back to goals</Button>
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
	title="Delete this goal?"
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
		gap: 20px;
		align-items: start;
	}

	@media (min-width: 900px) {
		/* Milestones take the wide main column; Description + Details share the
		   fixed 320px aside (Description above Details). minmax(0, …) keeps long
		   text from widening the grid past the viewport (the board's min-width:
		   0 lesson). */
		.detail {
			grid-template-columns: minmax(0, 1fr) 320px;
			grid-template-areas:
				'milestones description'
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
		box-shadow: var(--minerva-shadow-panel);
	}

	/* Head bar (audit B7): the heading wears a full-width bordered bar; the
	   content sits in its own padded body. */
	.panel h2 {
		margin: 0;
		padding: 12px 16px;
		border-bottom: var(--minerva-border-w) solid var(--minerva-border);
		font-size: 16px;
	}

	.panel-body {
		padding: var(--minerva-space-4);
	}

	/* "The fill" headline bar (roadmap 3.17): eyebrow, the tall thermo, figures. */
	.headline-fill {
		margin-bottom: var(--minerva-space-5);
	}

	.headline-fill .eyebrow {
		font-size: 11px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.1em;
		color: var(--minerva-fg-muted);
	}

	.headline-bar {
		display: flex;
		align-items: center;
		gap: 10px;
		margin-top: 8px;
		max-width: 520px;
	}

	.headline-bar .fill {
		flex: 1 1 auto;
		min-width: 120px;
	}

	.headline-fig {
		font-size: 15px;
		font-weight: 600;
		white-space: nowrap;
	}

	.description-panel p {
		margin: 0;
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
		margin: 0;
		display: grid;
		gap: var(--minerva-space-3);
	}

	/* Small-caps slate terms, per the design system's label style. */
	.row dt {
		font-size: 11px;
		font-weight: 600;
		text-transform: uppercase;
		letter-spacing: 0.1em;
		color: var(--minerva-fg-muted);
	}

	.row dd {
		margin: 2px 0 0;
		font-size: 14.5px;
		min-width: 0;
	}

	.status-line {
		display: inline-flex;
		align-items: center;
		gap: var(--minerva-space-3);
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

	/* The handset strip (audit B6): manual explanation + override control.
	   Pen wash only when the status is actually hand-set — a computed goal's
	   strip is a plain surface bar. */
	.handset {
		display: flex;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
		padding: 10px 14px;
		margin-bottom: var(--minerva-space-4);
		border-radius: var(--minerva-radius);
		background: var(--minerva-surface);
		border: var(--minerva-border-w) solid var(--minerva-border);
	}

	.handset.manual {
		background: var(--minerva-manual-wash);
		border-color: transparent;
	}

	.handset-txt {
		font-size: 13.5px;
	}

	.handset-txt b {
		font-weight: 700;
	}

	.handset .computed {
		font-size: 12px;
		font-weight: 500;
		color: var(--minerva-fg-muted);
	}

	.handset-actions {
		margin-left: auto;
		display: flex;
		align-items: center;
		gap: 10px;
	}

	.owner-line {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
	}

	.owner-line > :last-child {
		flex: 1 1 auto;
		min-width: 0;
	}

	.avatar-spacer {
		width: 24px;
		height: 24px;
		flex: 0 0 auto;
	}

	/* The destructive foot of the Details panel: a full-width hairline sets it
	   apart from the rows above (the milestone detail's delete-zone). */
	.delete-zone {
		margin-top: var(--minerva-space-5);
		padding-top: var(--minerva-space-4);
		border-top: var(--minerva-border-w) solid var(--minerva-border);
	}
</style>
