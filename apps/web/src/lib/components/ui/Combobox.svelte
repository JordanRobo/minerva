<script lang="ts">
	import { Combobox } from 'bits-ui';
	import Icon from '../icons/Icon.svelte';

	// Shared searchable picker on Bits UI Combobox (D18): server-driven — the
	// page owns the options and the search (`onsearch` fires on every typed
	// character; the page debounces and refetches). The wrapper never filters.
	// Bits writes the picked option's label into its own input box, so the
	// label survives the page swapping `options` underneath it; Bits also
	// keeps the old value while the user edits the text, so `oninput` clears
	// `value` — changed text never sits on a stale selection. The clear is a
	// direct assignment, which Bits does not report, so `onchange` stays
	// user-picks-only like Select. `allowDeselect={false}`: clicking the
	// selected row only closes, so a visible label never sits behind an empty
	// value. `id` flows to the input so a <label for> pairs with it.
	let {
		id = undefined,
		value = $bindable(''),
		options,
		query = $bindable(''),
		onsearch,
		onchange,
		loading = false,
		emptyText = 'Nothing found.',
		placeholder = '',
		disabled = false,
		open = $bindable(false),
		...rest
	}: {
		id?: string;
		value?: string;
		options: { value: string; label: string; description?: string }[];
		query?: string;
		onsearch?: (query: string) => void;
		/** User-initiated picks only — typing, clearing and programmatic value changes do not fire it. */
		onchange?: (value: string) => void;
		loading?: boolean;
		emptyText?: string;
		placeholder?: string;
		disabled?: boolean;
		open?: boolean;
	} & Record<string, unknown> = $props();

	function handleInput(e: Event) {
		query = (e.currentTarget as HTMLInputElement).value;
		value = '';
		onsearch?.(query);
	}

	function handleValueChange(v: string) {
		if (v !== '') query = options.find((o) => o.value === v)?.label ?? v;
		onchange?.(v);
	}

	const liveText = $derived(
		loading ? 'Loading options' : open && options.length === 0 ? emptyText : ''
	);
</script>

<!-- Bits UI Combobox (D18): the primitive owns open state, keyboard handling
     (typing opens, arrows highlight, Enter picks, Escape closes with focus
     staying on the input), outside-click close, ARIA and focus — focus never
     leaves the input (descendant pattern via aria-activedescendant). The
     content is portaled to <body> on the Select's listbox chrome. -->
<div class="minerva-combobox">
	<Combobox.Root
		type="single"
		{disabled}
		allowDeselect={false}
		bind:open
		bind:value
		onValueChange={handleValueChange}
	>
		<Combobox.Input id={id} {placeholder} oninput={handleInput} {...rest}>
			{#snippet child({ props })}
				<!-- {...props} before the explicit onclick (known trap): the spread
				     carries Bits' handlers; clicking a field that is already open
				     must not close it while the caret is being repositioned, so the
				     input only opens — the chevron toggles, Escape/outside close. -->
				<input {...props} class="minerva-combobox-input" onclick={() => (open = true)} />
			{/snippet}
		</Combobox.Input>
		<Combobox.Trigger>
			{#snippet child({ props })}
				<button {...props} class="minerva-combobox-trigger" aria-label="Toggle options">
					<span class="chev"><Icon name="chevron" size={16} /></span>
				</button>
			{/snippet}
		</Combobox.Trigger>
		<Combobox.Portal>
			<Combobox.Content sideOffset={4}>
				{#snippet child({ wrapperProps, props })}
					<div {...wrapperProps}>
						<div {...props} class="minerva-combobox-content">
							{#each options as o (o.value)}
								<Combobox.Item value={o.value} label={o.label}>
									{#snippet child({ props, selected })}
										<div {...props} class="minerva-combobox-item">
											<span class="item-text">
												<span class="item-label">{o.label}</span>
												{#if o.description}
													<span class="item-desc">{o.description}</span>
												{/if}
											</span>
											{#if selected}
												<span class="check"><Icon name="check" size={16} /></span>
											{/if}
										</div>
									{/snippet}
								</Combobox.Item>
							{/each}
							{#if loading}
								<div class="minerva-combobox-status">Loading…</div>
							{:else if options.length === 0}
								<div class="minerva-combobox-status">{emptyText}</div>
							{/if}
						</div>
					</div>
				{/snippet}
			</Combobox.Content>
		</Combobox.Portal>
	</Combobox.Root>
	<span class="vh" role="status">{liveText}</span>
</div>

<style>
	/* Field: Input.svelte's look (44px, 6px radius, accent focus ring) with
	   the Select's chevron as a real toggle button at the right edge. */
	.minerva-combobox {
		position: relative;
	}

	.minerva-combobox-input {
		width: 100%;
		min-height: var(--minerva-control-h);
		padding: 10px 44px 10px 14px;
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
		background: var(--minerva-surface);
		color: var(--minerva-fg);
		font-family: inherit;
		font-size: 15px;
	}

	.minerva-combobox-input::placeholder {
		color: var(--minerva-fg-muted);
	}

	.minerva-combobox-input:focus {
		outline: 2px solid var(--minerva-accent);
		border-color: var(--minerva-accent);
	}

	.minerva-combobox-input[data-disabled] {
		opacity: 0.55;
		cursor: not-allowed;
	}

	.minerva-combobox-trigger {
		position: absolute;
		top: var(--minerva-border-w);
		right: var(--minerva-border-w);
		bottom: var(--minerva-border-w);
		width: 44px;
		display: flex;
		align-items: center;
		justify-content: center;
		border: 0;
		border-radius: 0 var(--minerva-radius) var(--minerva-radius) 0;
		background: none;
		color: var(--minerva-fg-muted);
		cursor: pointer;
	}

	.minerva-combobox-trigger:hover {
		color: var(--minerva-fg);
	}

	.minerva-combobox-trigger[data-disabled] {
		opacity: 0.55;
		cursor: not-allowed;
	}

	.chev {
		display: flex;
		transform: rotate(90deg); /* the shared chevron points left */
	}

	/* Listbox: the Select's chrome exactly — portaled, z-index 50 (above the
	   popovers at 40), floating-ui shadow, anchored to the input's width. */
	.minerva-combobox-content {
		z-index: 50;
		width: max-content;
		min-width: var(--bits-combobox-anchor-width);
		max-width: calc(100vw - 32px);
		max-height: min(320px, calc(100vh - 32px));
		overflow-y: auto;
		padding: var(--minerva-space-1) 0;
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
		background: var(--minerva-surface);
		color: var(--minerva-fg);
		box-shadow: 0 12px 32px color-mix(in oklch, var(--minerva-fg) 14%, transparent);
	}

	.minerva-combobox-item {
		display: flex;
		align-items: center;
		gap: var(--minerva-space-2);
		min-height: var(--minerva-control-h); /* ≥44px touch target */
		padding: 6px 14px;
		font-size: 14.5px;
		cursor: pointer;
	}

	.minerva-combobox-item[data-highlighted] {
		background: color-mix(in oklch, var(--minerva-fg) 6%, transparent);
	}

	.item-text {
		flex: 1;
		min-width: 0;
	}

	.item-label {
		display: block;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.item-desc {
		display: block;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: 12.5px;
		color: var(--minerva-fg-muted);
	}

	.check {
		display: flex;
		color: var(--minerva-accent);
	}

	/* Loading/empty notice: a plain row, never an option — no handlers, so
	   the keyboard never lands on it; the role="status" span announces it. */
	.minerva-combobox-status {
		min-height: var(--minerva-control-h);
		display: flex;
		align-items: center;
		padding: 6px 14px;
		font-size: 14.5px;
		color: var(--minerva-fg-muted);
	}
</style>
