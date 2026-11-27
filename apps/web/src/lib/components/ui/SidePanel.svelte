<script lang="ts">
	import { Dialog } from 'bits-ui';
	import type { Snippet } from 'svelte';
	import Icon from '../icons/Icon.svelte';

	// A right-edge sheet on Bits UI Dialog (D18 — there is no Sheet primitive, so a
	// Dialog styled from the right). The parent binds `open`; every close attempt
	// (Escape, overlay click, the header button) funnels through setOpen, which
	// honours `busy` and lets onClose veto by returning false (the AddTaskPanel
	// discard guard). A parent-driven open=false (e.g. after a successful submit)
	// must not re-fire onClose — it is reserved for user-initiated closes, like
	// ConfirmDialog's contract.
	let {
		open = $bindable(false),
		title,
		description,
		onClose,
		children,
		footer,
		busy = false
	}: {
		open?: boolean;
		title: string;
		description?: string;
		onClose: () => void | boolean;
		children?: Snippet;
		footer?: Snippet;
		busy?: boolean;
	} = $props();

	let bitsOpen = $state(false);
	let bodyRef: HTMLDivElement | null = $state(null);

	function setOpen(next: boolean) {
		if (!next && busy) return;
		if (!next && onClose() === false) return;
		bitsOpen = next;
		open = next;
	}

	const getOpen = () => bitsOpen;

	// Mirror the parent's one-way writes into Bits UI's state. A parent close
	// must not re-fire onClose (see above); a parent open is the only other way
	// the panel appears.
	$effect(() => {
		if (open && !bitsOpen) bitsOpen = true;
		else if (!open && bitsOpen) bitsOpen = false;
	});

	// Bits UI's default would focus the first tabbable in the whole panel — the
	// header's close button. A form sheet starts on its first field; with none
	// rendered yet (e.g. while data loads) fall back to the panel itself.
	function onOpenAutoFocus(e: Event) {
		e.preventDefault();
		const first = bodyRef?.querySelector<HTMLElement>(
			'input, select, textarea, button, a[href], [tabindex]:not([tabindex="-1"])'
		);
		(first ?? bodyRef?.closest<HTMLElement>('[role="dialog"]'))?.focus();
	}
</script>

<Dialog.Root bind:open={getOpen, setOpen}>
	<Dialog.Portal>
		<Dialog.Overlay />
		<Dialog.Content onOpenAutoFocus={onOpenAutoFocus}>
			{#snippet child({ props })}
				<div {...props} class="minerva-side-panel">
					<header class="sp-head">
						<div class="sp-head-text">
							<Dialog.Title>
								{#snippet child({ props })}
									<h2 {...props}>{title}</h2>
								{/snippet}
							</Dialog.Title>
							{#if description}
								<Dialog.Description>
									{#snippet child({ props })}
										<p {...props}>{description}</p>
									{/snippet}
								</Dialog.Description>
							{/if}
						</div>
						<Dialog.Close>
							{#snippet child({ props })}
								<button {...props} class="sp-close" type="button" aria-label={`Close ${title}`}>
									<Icon name="close" size={18} />
								</button>
							{/snippet}
						</Dialog.Close>
					</header>
					<div class="sp-body" bind:this={bodyRef}>
						{@render children?.()}
					</div>
					{#if footer}
						<footer class="sp-foot">{@render footer()}</footer>
					{/if}
				</div>
			{/snippet}
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>

<style>
	.sp-head {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: var(--minerva-space-3);
		padding: var(--minerva-space-4) var(--minerva-space-5);
		border-bottom: var(--minerva-border-w) solid var(--minerva-border);
	}

	.sp-head-text {
		min-width: 0;
	}

	.sp-head h2 {
		margin: 0;
		font-size: 18px;
	}

	.sp-head p {
		margin: 4px 0 0;
		font-size: 13.5px;
		color: var(--minerva-fg-muted);
	}

	/* Same icon-button pattern as Banner's dismiss (native button resets). */
	.sp-close {
		flex: 0 0 auto;
		width: 30px;
		height: 30px;
		display: grid;
		place-items: center;
		border: 0;
		border-radius: var(--minerva-radius);
		background: transparent;
		color: var(--minerva-fg-muted);
		cursor: pointer;
	}

	.sp-close:hover {
		background: color-mix(in oklch, var(--minerva-fg) 6%, transparent);
		color: var(--minerva-fg);
	}

	.sp-body {
		flex: 1;
		overflow-y: auto;
		padding: var(--minerva-space-5);
		display: flex;
		flex-direction: column;
		gap: var(--minerva-space-4);
	}

	.sp-foot {
		display: flex;
		justify-content: flex-end;
		gap: 10px;
		padding: var(--minerva-space-4) var(--minerva-space-5);
		border-top: var(--minerva-border-w) solid var(--minerva-border);
	}
</style>
