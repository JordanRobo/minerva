<script lang="ts">
	import { tick } from 'svelte';
	import Button from '../ui/Button.svelte';
	import Field from '../ui/Field.svelte';
	import FormAlert from '../ui/FormAlert.svelte';
	import ConfirmDialog from '../ui/ConfirmDialog.svelte';
	import Skeleton from '../ui/Skeleton.svelte';
	import Textarea from '../ui/Textarea.svelte';
	import { apiRequest } from '#lib/api';
	import type { CurrentUser, TaskComment, CommentPage } from '#lib/server/api';
	import { canEditComment, canDeleteComment } from '#lib/permissions';
	import { COMMENT_MAX, commentValidationError, commentErrorMessage } from '#lib/comment-form';

	// Roadmap 4.2: the task detail page's comments panel (3.12, D20). Reads and
	// writes live entirely here. Commenting touches nothing on the task — its
	// updated_at and status stay as they were — so a success NEVER re-reads the
	// task; `onrefresh` is only for the ambiguous-404 paths that may mean the
	// task itself is gone (it resolves false when the page has switched to its
	// not-found state).
	// The list is fetched separately from the task (a failed comments read must
	// not fail the page — the milestone-title principle), oldest first through
	// the D16 envelope with "Show more" appends.
	let {
		taskId,
		user,
		canEdit = false,
		onannounce,
		onnotice,
		onrefresh,
		ondirty,
		discardNonce = 0,
		...rest
	}: {
		taskId: string;
		user: CurrentUser;
		canEdit?: boolean;
		/** Successes for the page's visually hidden polite live region. */
		onannounce?: (msg: string) => void;
		/** Visible failures for the page's under-header notice region. */
		onnotice?: (msg: string) => void;
		/** Re-reads the task on a 404 that may mean it is gone; false if so. */
		onrefresh?: () => Promise<boolean>;
		/** Reports unsent draft / unsaved edit state to the page's nav guard. */
		ondirty?: (isDirty: boolean) => void;
		/** The page increments this when a vetoed navigation was discarded. */
		discardNonce?: number;
	} & Record<string, unknown> = $props();

	let comments = $state<TaskComment[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let failed = $state(false);
	let moreBusy = $state(false);
	// A plain counter (the page's pattern): it drops stale list responses when
	// the id changes mid-flight, so navigating between two tasks never shows
	// the other's thread.
	let gen = 0;

	// One comment mutation in flight at a time — the form and every comment
	// control disable while pending.
	let busy = $state(false);

	const PAGE_LIMIT = 50;

	const ADD_MSG = {
		taskGone: 'That task no longer exists.',
		permission: "You don't have permission to comment.",
		generic: 'Something went wrong adding the comment. Please try again.'
	};
	const EDIT_MSG = {
		taskGone: 'That task no longer exists.',
		permission: 'You can only edit your own comments.',
		generic: 'Something went wrong saving the comment. Please try again.'
	};
	const DELETE_MSG = {
		taskGone: 'That task no longer exists.',
		permission: "You can't delete this comment.",
		generic: 'Something went wrong deleting the comment. Please try again.'
	};

	// --- add form ---
	let draft = $state('');
	let addError = $state<string | null>(null);
	let addAlertEl: HTMLDivElement | null = $state(null);

	// --- inline edit (one comment at a time) ---
	let editingId = $state<string | null>(null);
	let editOriginal = '';
	let editText = $state('');
	let editError = $state<string | null>(null);
	let editAlertEl: HTMLDivElement | null = $state(null);
	let discardEditOpen = $state(false);

	// The delete confirm's target; null closes the dialog.
	let deleteTarget = $state<TaskComment | null>(null);

	let headingEl: HTMLHeadingElement | null = $state(null);

	const dirty = $derived(
		draft.trim() !== '' || (editingId !== null && editText.trim() !== editOriginal.trim())
	);

	// Reset + reload keyed on the task alone (the RelationPanel lesson: reading
	// the form state here would re-run the effect on every keystroke).
	$effect(() => {
		draft = '';
		addError = null;
		closeEdit();
		deleteTarget = null;
		load(taskId);
	});

	// Report the draft/edit state to the page so its navigation guard can veto.
	$effect(() => ondirty?.(dirty));

	// The page's discard confirm (shared with the task form) clears the panel's
	// unsent work when its nonce moves.
	let seenNonce = 0;
	$effect(() => {
		const n = discardNonce;
		if (n !== seenNonce) {
			seenNonce = n;
			draft = '';
			addError = null;
			closeEdit();
		}
	});

	async function load(id: string) {
		const g = ++gen;
		loading = true;
		failed = false;
		const res = await apiRequest<CommentPage>('GET', `/api/tasks/${id}/comments?limit=${PAGE_LIMIT}&offset=0`);
		if (g !== gen) return;
		if (res.ok) {
			comments = res.data.items;
			total = res.data.total;
		} else {
			comments = [];
			total = 0;
			failed = true;
		}
		loading = false;
	}

	async function showMore() {
		if (moreBusy || busy) return;
		const g = gen;
		moreBusy = true;
		const res = await apiRequest<CommentPage>(
			'GET',
			`/api/tasks/${taskId}/comments?limit=${PAGE_LIMIT}&offset=${comments.length}`
		);
		moreBusy = false;
		if (g !== gen || !res.ok) return; // a failed append just leaves the thread as it was
		const seen = new Set(comments.map((c) => c.id));
		comments = [...comments, ...res.data.items.filter((c) => !seen.has(c.id))];
		total = res.data.total;
	}

	async function focusDraft() {
		await tick();
		document.getElementById('comment-draft')?.focus();
	}

	async function addComment() {
		if (busy) return;
		addError = null;
		const invalid = commentValidationError(draft);
		if (invalid) {
			addError = invalid;
			await focusDraft();
			return;
		}
		busy = true;
		const res = await apiRequest<TaskComment>('POST', `/api/tasks/${taskId}/comments`, { body: draft });
		busy = false;
		if (res.ok) {
			// Only append when the whole thread was on screen before the add;
			// otherwise the new comment lives on an unloaded page.
			const wasComplete = !failed && comments.length >= total;
			if (wasComplete) comments = [...comments, res.data];
			total += 1;
			failed = false;
			draft = '';
			onannounce?.(
				wasComplete ? 'Comment added.' : 'Comment added at the end of the thread. Show more to see it.'
			);
			await focusDraft();
		} else if (res.status === 404) {
			// Only the task can be missing on add; re-reading ours tells us.
			if ((await onrefresh?.()) === false) return;
			addError = ADD_MSG.taskGone;
			await tick();
			addAlertEl?.focus();
		} else {
			addError = commentErrorMessage(res, ADD_MSG);
			await tick();
			addAlertEl?.focus();
		}
	}

	function startEdit(c: TaskComment) {
		if (busy || editingId !== null) return;
		editingId = c.id;
		editOriginal = c.body;
		editText = c.body;
		editError = null;
		void tick().then(() => document.getElementById(editAreaId(c.id))?.focus());
	}

	function closeEdit() {
		editingId = null;
		editText = '';
		editOriginal = '';
		editError = null;
		discardEditOpen = false;
	}

	// The question is about the edit only: a separate unsent draft must not
	// make an unchanged Cancel prompt.
	function cancelEdit() {
		if (editingId !== null && editText.trim() !== editOriginal.trim()) discardEditOpen = true;
		else closeEdit();
	}

	function editAreaId(id: string) {
		return `comment-edit-${id}`;
	}

	function editControlId(id: string) {
		return `comment-edit-btn-${id}`;
	}

	function dropComment(id: string) {
		comments = comments.filter((c) => c.id !== id);
		total = Math.max(0, total - 1);
	}

	async function saveEdit(c: TaskComment) {
		if (busy) return;
		editError = null;
		if (editText.trim() === editOriginal.trim()) {
			closeEdit(); // unchanged (trimmed-equal): exit without a request
			return;
		}
		const invalid = commentValidationError(editText);
		if (invalid) {
			editError = invalid;
			await tick();
			document.getElementById(editAreaId(c.id))?.focus();
			return;
		}
		busy = true;
		const res = await apiRequest<TaskComment>('PUT', `/api/tasks/${taskId}/comments/${c.id}`, {
			body: editText
		});
		busy = false;
		if (res.ok) {
			comments = comments.map((x) => (x.id === c.id ? res.data : x));
			closeEdit();
			onannounce?.('Comment updated.');
			await tick();
			document.getElementById(editControlId(c.id))?.focus();
		} else if (res.status === 404 && res.code === 'comment_not_found') {
			dropComment(c.id);
			closeEdit();
			onnotice?.('That comment no longer exists.');
		} else if (res.status === 404) {
			closeEdit();
			if ((await onrefresh?.()) === false) return; // page switched to not-found
			onnotice?.(EDIT_MSG.taskGone);
		} else {
			editError = commentErrorMessage(res, EDIT_MSG);
			await tick();
			editAlertEl?.focus();
		}
	}

	function askDelete(c: TaskComment) {
		if (busy) return;
		deleteTarget = c;
	}

	async function confirmDelete() {
		const c = deleteTarget;
		if (!c || busy) return;
		busy = true;
		const res = await apiRequest<null>('DELETE', `/api/tasks/${taskId}/comments/${c.id}`);
		busy = false;
		if (res.ok) {
			dropComment(c.id);
			deleteTarget = null;
			if (editingId === c.id) closeEdit();
			onannounce?.('Comment deleted.');
			await tick();
			headingEl?.focus();
			return;
		}
		const msg = commentErrorMessage(res, DELETE_MSG);
		if (res.status === 404 && res.code !== 'comment_not_found') {
			deleteTarget = null;
			if ((await onrefresh?.()) === false) return; // page switched to not-found
		} else {
			deleteTarget = null;
		}
		onnotice?.(msg);
	}

	function authorLabel(c: TaskComment): string {
		if (!c.author) return 'Former member';
		return c.author.display_name + (c.author.active ? '' : ' (deactivated)');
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

<section class="panel" aria-labelledby="comments-heading" {...rest}>
	<!-- tabindex lets a completed delete move focus here; the element is not
	     otherwise keyboard-reachable. -->
	<h2 id="comments-heading" tabindex="-1" bind:this={headingEl}>
		Comments
		{#if !loading && !failed}<span class="count">{total}</span>{/if}
	</h2>

	{#if loading}
		<div class="sk-list" role="status">
			<p class="vh">Loading comments…</p>
			{#each [0, 1] as i (i)}
				<div class="sk-row">
					<Skeleton variant="circle" />
					<span class="sk-lines"><Skeleton width="140px" /><Skeleton /></span>
				</div>
			{/each}
		</div>
	{:else if failed}
		<div class="panel-error">
			<FormAlert>Couldn't load the comments.</FormAlert>
			<Button variant="secondary" onclick={() => load(taskId)}>Try again</Button>
		</div>
	{:else if comments.length === 0}
		<p class="none">No comments yet.</p>
	{:else}
		<ol class="thread">
			{#each comments as c (c.id)}
				<li class="comment">
					<header class="comment-head">
						<span class="author">{authorLabel(c)}</span>
						<span class="fig stamp">{fmtStamp(c.created_at)}</span>
						{#if c.updated_at !== c.created_at}
							<span class="edited">edited <span class="fig">{fmtStamp(c.updated_at)}</span></span>
						{/if}
						{#if (canEdit && canEditComment(user, c)) || canDeleteComment(user, c)}
							<div class="comment-actions">
								{#if canEdit && canEditComment(user, c)}
									<!-- No class here: Button spreads {...rest} after its own
									     class, so a passed class would drop the .btn base
									     (the RelationPanel lesson). -->
									<Button
										id={editControlId(c.id)}
										variant="ghost"
										disabled={busy || (editingId !== null && editingId !== c.id)}
										onclick={() => startEdit(c)}
									>
										Edit
									</Button>
								{/if}
								{#if canDeleteComment(user, c)}
									<Button variant="ghost" disabled={busy} onclick={() => askDelete(c)}>Delete</Button>
								{/if}
							</div>
						{/if}
					</header>
					{#if editingId === c.id}
						<div class="edit-wrap">
							<Textarea
								id={editAreaId(c.id)}
								rows={4}
								bind:value={editText}
								disabled={busy}
								aria-label="Edit comment"
							/>
							{#if editError}
								<FormAlert bind:ref={editAlertEl}>{editError}</FormAlert>
							{/if}
							<div class="edit-row">
								<Button variant="secondary" disabled={busy} onclick={cancelEdit}>Cancel</Button>
								<Button variant="primary" disabled={busy} onclick={() => saveEdit(c)}>Save</Button>
							</div>
						</div>
					{:else}
						<!-- Plain text with line breaks kept; Svelte escapes it, so it is
						     never rendered as HTML. -->
						<p class="body">{c.body}</p>
					{/if}
				</li>
			{/each}
		</ol>
		{#if comments.length < total}
			<div class="more-row">
				<Button variant="secondary" disabled={moreBusy || busy} onclick={showMore}>Show more</Button>
			</div>
		{/if}
	{/if}

	{#if canEdit}
		<div class="add-form">
			<Field
				id="comment-draft"
				label="Add a comment"
				input="textarea"
				rows={3}
				hint="Up to {COMMENT_MAX} characters."
				bind:value={draft}
				disabled={busy}
			/>
			<div class="form-row">
				<Button variant="primary" disabled={busy} onclick={addComment}>Add comment</Button>
			</div>
			{#if addError}
				<FormAlert bind:ref={addAlertEl}>{addError}</FormAlert>
			{/if}
		</div>
	{/if}
</section>

<!-- Dirty Cancel of an inline edit — the same question the page's guard asks. -->
<ConfirmDialog
	open={discardEditOpen}
	title="Discard your changes?"
	message="What you've changed will be lost."
	confirmLabel="Discard"
	onConfirm={closeEdit}
	onClose={() => (discardEditOpen = false)}
/>

<!-- The destructive-action confirm for deletes (D18 Dialog: focus trap,
     Escape, focus return; busy refuses every close while pending). -->
<ConfirmDialog
	open={deleteTarget !== null}
	title="Delete this comment?"
	message="This can't be undone."
	confirmLabel="Delete"
	busy={busy}
	onConfirm={confirmDelete}
	onClose={() => (deleteTarget = null)}
/>

<style>
	/* The detail page's panel chrome, kept consistent with Details, Description
	   and Relations (tokens only). */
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

	.panel h2:focus-visible {
		outline: 2px solid var(--minerva-accent);
		outline-offset: 2px;
	}

	.count {
		color: var(--minerva-fg-muted);
		font-variant-numeric: tabular-nums;
	}

	.none {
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

	/* Loading: the PageSkeleton language inside the panel. */
	.sk-list {
		display: grid;
		gap: var(--minerva-space-4);
		margin-top: var(--minerva-space-4);
	}

	.sk-row {
		display: flex;
		align-items: flex-start;
		gap: var(--minerva-space-3);
	}

	.sk-lines {
		display: grid;
		gap: 6px;
		flex: 1;
		padding-top: 4px;
	}

	.thread {
		list-style: none;
		margin: var(--minerva-space-4) 0 0;
		padding: 0;
		display: grid;
		gap: var(--minerva-space-5);
	}

	.comment {
		min-width: 0;
	}

	.comment-head {
		display: flex;
		align-items: baseline;
		flex-wrap: wrap;
		gap: 2px 10px;
		min-width: 0;
	}

	.author {
		font-size: 14px;
		font-weight: 600;
	}

	.stamp,
	.edited {
		font-size: 12.5px;
		color: var(--minerva-fg-muted);
	}

	/* The row's actions hug the right edge, muted until hovered (the Relations
	   remove treatment, text instead of a glyph). */
	.comment-actions {
		margin-left: auto;
		display: flex;
		gap: 4px;
	}

	:global(.comment-actions button) {
		color: var(--minerva-fg-muted);
	}

	:global(.comment-actions button:hover) {
		color: var(--minerva-fg);
	}

	/* Line breaks kept, long lines wrapped — plain text only. */
	.body {
		margin: 6px 0 0;
		font-size: 14.5px;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}

	.edit-wrap {
		margin-top: var(--minerva-space-3);
		display: grid;
		gap: var(--minerva-space-3);
		min-width: 0;
	}

	.edit-row,
	.form-row {
		display: flex;
		gap: 10px;
	}

	.more-row {
		margin-top: var(--minerva-space-4);
	}

	.add-form {
		margin-top: var(--minerva-space-5);
		display: grid;
		gap: var(--minerva-space-3);
		min-width: 0;
	}
</style>
