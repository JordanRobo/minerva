<script lang="ts">
	import { tick } from 'svelte';
	import { Dialog, RadioGroup } from 'bits-ui';
	import Button from './Button.svelte';
	import FormAlert from './FormAlert.svelte';
	import ConfirmDialog from './ConfirmDialog.svelte';
	import StatusMark from './StatusMark.svelte';
	import { apiRequest } from '#lib/api';
	import type { Goal, Milestone, Status, StatusSource } from '#lib/server/api';
	import { STATUSES, statusLabel } from '#lib/status';
	import { statusOverrideErrorMessage } from '#lib/status-override';

	// Roadmap 4.4 step 3: the shared manual-status control for the goal and
	// milestone detail pages (D12 — the hand-set status sticks until returned;
	// D21 — every real set/clear lands in the progress history). The page owns
	// the status display (StatusMark, HoldMark, tint, sentence); this sits
	// beneath it and only writes: PUT /api/{kind}s/{id}/status-override pins a
	// status by hand, DELETE on the same path hands it back to computed. Both
	// verbs answer 200 with the updated entity, which goes to onchange so the
	// page's own state follows from the response. The page gates render on
	// can(role, 'edit') — Read-only renders nothing here. The shared
	// ConfirmDialog cannot host the radio group (its body is one fixed <p>),
	// so the set/change dialog is Bits Dialog on the same dialogs.css chrome
	// with the same refuse-to-close-while-busy contract; the return-to-
	// computed confirmation is the plain ConfirmDialog itself.
	let {
		kind,
		id,
		status,
		statusSource,
		automaticStatus,
		title,
		onchange,
		onmissing,
		disabled = false,
		busy = $bindable(false)
	}: {
		kind: 'goal' | 'milestone';
		id: string;
		status: Status;
		statusSource: StatusSource;
		automaticStatus: Status;
		title: string;
		onchange: (updated: Goal | Milestone) => void;
		/** The entity is gone (404 on either verb): the page shows its own not-found state. */
		onmissing: () => void;
		/** The page's other writers (owner picker, edit save) hold this control. */
		disabled?: boolean;
		/** Out to the page: one of this control's requests is in flight. */
		busy?: boolean;
	} = $props();

	const path = $derived(`/api/${kind}s/${id}/status-override`);

	// --- set / change dialog ---
	let setDialogOpen = $state(false);
	let picked = $state('');
	let setError = $state<string | null>(null);
	let setAlertEl: HTMLDivElement | null = $state(null);

	// Automatic: any pick is allowed — even the value computed right now, which
	// pins the status by hand. Manual: the current override is preselected and
	// an equal pick would be a no-op, so it doesn't enable the button.
	const canSet = $derived(picked !== '' && (statusSource !== 'manual' || picked !== status));

	// --- return to computed ---
	let returnOpen = $state(false);
	let returnError = $state<string | null>(null);

	const returnMessage = $derived(
		`The status will go back to ${statusLabel(automaticStatus)}, worked out from ${
			kind === 'goal' ? 'its milestones' : 'task progress and the target date'
		}. The change is recorded in the progress history.`
	);

	let liveMsg = $state('');
	let actionsEl: HTMLDivElement | null = $state(null);

	// One request in flight at a time across both dialogs. Every set-dialog
	// close attempt (Escape, overlay, Cancel) funnels through this binding and
	// is refused while busy — ConfirmDialog's own busy contract covers the
	// other dialog. The page reads `busy` to hold its owner picker and Edit.
	function openSetDialog() {
		if (busy) return;
		picked = statusSource === 'manual' ? status : '';
		setError = null;
		setDialogOpen = true;
	}

	function openReturnDialog() {
		if (busy) return;
		returnError = null;
		returnOpen = true;
	}

	function trySetOpen(next: boolean) {
		if (!next && busy) return;
		setDialogOpen = next;
	}
	const getSetOpen = () => setDialogOpen;

	// Success order: hand the response to the page, then close first and take
	// focus after. Bits restores focus to the trigger when its dialog unmounts,
	// but the resting trigger just swapped (Set by hand <-> Change status), so
	// Bits falls back to <body>. Closing before we focus puts our focus after
	// that restore; the dialog card has no outro to wait on.
	async function succeed(updated: Goal | Milestone, message: string, close: () => void) {
		liveMsg = message;
		onchange(updated);
		close();
		await tick();
		actionsEl?.querySelector('button')?.focus();
	}

	async function submitSet() {
		if (busy || picked === '') return;
		busy = true;
		setError = null;
		const res = await apiRequest<Goal | Milestone>('PUT', path, { status: picked });
		busy = false;
		if (res.ok) {
			await succeed(res.data, `Status set to ${statusLabel(picked as Status)} by hand.`, () => {
				setDialogOpen = false;
			});
		} else if (res.status === 404) {
			setDialogOpen = false;
			onmissing();
		} else {
			// The dialog stays open with the selection intact; the page is untouched.
			setError = statusOverrideErrorMessage(res);
			await tick();
			setAlertEl?.focus();
		}
	}

	async function confirmReturn() {
		if (busy) return;
		busy = true;
		returnError = null;
		const res = await apiRequest<Goal | Milestone>('DELETE', path);
		busy = false;
		if (res.ok) {
			await succeed(
				res.data,
				`Status returned to computed: ${statusLabel(res.data.automatic_status)}.`,
				() => {
					returnOpen = false;
				}
			);
		} else if (res.status === 404) {
			returnOpen = false;
			onmissing();
		} else {
			returnError = statusOverrideErrorMessage(res);
		}
	}
</script>

<div class="override" bind:this={actionsEl}>
	{#if statusSource === 'manual'}
		<Button variant="secondary" disabled={disabled} onclick={openSetDialog}>Change status</Button>
		<Button variant="ghost" disabled={disabled} onclick={openReturnDialog}>Return to computed</Button>
	{:else}
		<Button variant="secondary" disabled={disabled} onclick={openSetDialog}>Set status by hand</Button>
	{/if}
</div>

<div class="vh" aria-live="polite">{liveMsg}</div>

<Dialog.Root bind:open={getSetOpen, trySetOpen}>
	<Dialog.Portal>
		<Dialog.Overlay />
		<Dialog.Content>
			{#snippet child({ props })}
				<div {...props} class="override-dialog minerva-dialog-card">
					<Dialog.Title>
						{#snippet child({ props })}
							<h2 {...props}>Set status by hand</h2>
						{/snippet}
					</Dialog.Title>

					<div class="status-radios">
						<RadioGroup.Root aria-label={`Status for ${title}`} orientation="vertical" bind:value={picked} disabled={busy}>
							{#each STATUSES as s (s)}
								<RadioGroup.Item value={s}>
									{#snippet child({ props })}
										<button {...props} type="button" class="status-option">
											<span class="radio-dot" aria-hidden="true"></span>
											<StatusMark status={s} />
										</button>
									{/snippet}
								</RadioGroup.Item>
							{/each}
						</RadioGroup.Root>
					</div>

					<p class="computed-now">
						Computed right now:
						<StatusMark status={automaticStatus} />
					</p>

					<Dialog.Description>
						{#snippet child({ props })}
							<p {...props} class="stays-note">
								This stays until you return it to computed. The change is recorded in the progress
								history.
							</p>
						{/snippet}
					</Dialog.Description>
					{#if kind === 'milestone'}
						<p class="rollup-note">Goals this milestone belongs to will count the status you set.</p>
					{/if}

					{#if setError}
						<div class="dialog-error">
							<FormAlert bind:ref={setAlertEl}>{setError}</FormAlert>
						</div>
					{/if}

					<div class="actions">
						<Button variant="secondary" disabled={busy} onclick={() => trySetOpen(false)}>Cancel</Button>
						<Button variant="primary" disabled={busy || !canSet} onclick={submitSet}>Set status</Button>
					</div>
				</div>
			{/snippet}
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>

<!-- Return-to-computed: the shared ConfirmDialog, its message naming the
     automatic status the page will fall back to. -->
<ConfirmDialog
	open={returnOpen}
	title="Return to computed status?"
	message={returnMessage}
	confirmLabel="Return to computed"
	busy={busy}
	error={returnError}
	onConfirm={confirmReturn}
	onClose={() => {
		returnOpen = false;
		returnError = null;
	}}
/>

<style>
	.override {
		display: flex;
		flex-wrap: wrap;
		gap: 10px;
		margin-top: 10px;
	}

	.override-dialog {
		width: min(480px, calc(100vw - 32px));
	}

	.override-dialog :global(h2) {
		margin: 0;
		font-size: 19px;
	}

	.status-radios {
		display: grid;
		gap: 8px;
		margin-top: var(--minerva-space-4);
	}

	/* Radio rows over the shared StatusMark — the pick list is the design
	   system's own status display, never a hand-rolled variant. */
	.status-option {
		display: flex;
		align-items: center;
		gap: var(--minerva-space-3);
		min-height: 44px;
		padding: 8px 12px;
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
		background: var(--minerva-surface);
		font-family: inherit;
		font-size: 14.5px;
		color: var(--minerva-fg);
		text-align: left;
		cursor: pointer;
		transition: border-color var(--minerva-motion-mid) var(--minerva-motion-ease-in-out);
	}

	.status-option:hover {
		border-color: var(--minerva-fg);
	}

	.status-option[data-state='checked'] {
		border-color: var(--minerva-accent);
	}

	.status-option[data-disabled] {
		opacity: 0.55;
		pointer-events: none;
	}

	.radio-dot {
		position: relative;
		width: 16px;
		height: 16px;
		flex: 0 0 auto;
		border: 1.5px solid var(--minerva-fg-muted);
		border-radius: var(--minerva-radius-pill);
	}

	.status-option[data-state='checked'] .radio-dot {
		border-color: var(--minerva-accent);
	}

	.status-option[data-state='checked'] .radio-dot::after {
		content: '';
		position: absolute;
		inset: 3px;
		border-radius: var(--minerva-radius-pill);
		background: var(--minerva-accent);
	}

	.computed-now {
		display: flex;
		align-items: center;
		gap: var(--minerva-space-2);
		margin: var(--minerva-space-4) 0 0;
		font-size: 13.5px;
		color: var(--minerva-fg-muted);
	}

	.computed-now :global(.label) {
		/* The reference line is secondary text; the dot keeps the hue, the
		   label drops to the muted size so it reads as a note, not a second
		   status display. */
		font-size: 12px;
		color: var(--minerva-fg-muted);
	}

	/* The stays sentence and the milestone rollup note (ConfirmDialog's
	   message shape: muted, one line each). */
	.stays-note,
	.rollup-note {
		margin: 8px 0 0;
		font-size: 13.5px;
		color: var(--minerva-fg-muted);
	}

	.dialog-error {
		margin-top: var(--minerva-space-4);
	}

	.actions {
		display: flex;
		justify-content: flex-end;
		gap: 10px;
		margin-top: var(--minerva-space-5);
	}
</style>
