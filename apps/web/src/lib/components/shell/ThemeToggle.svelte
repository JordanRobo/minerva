<script lang="ts">
	import { ToggleGroup } from 'bits-ui';
	import { getTheme, setTheme, type ThemeMode } from '$lib/theme';

	// The appearance choice, shared by the desktop user menu and the mobile
	// sheet. Content mounts fresh each time a menu opens, so reading the
	// stored mode on mount keeps both instances honest.
	// bind:value: re-clicking the pressed item makes Bits write '' — the
	// effect forces the stored theme back so a choice is never blank.
	let value = $state('');

	$effect(() => {
		if (!value) {
			value = getTheme();
			return;
		}
		setTheme(value as ThemeMode);
	});
</script>

<div class="theme">
	<span class="theme-label" id="theme-label">Appearance</span>
	<!-- Bits child snippets (the board's tab-strip pattern): the classes land
	     on plain elements so Svelte keeps the scoped styles. -->
	<ToggleGroup.Root type="single" bind:value>
		{#snippet child({ props })}
			<div {...props} class="segs" aria-labelledby="theme-label">
				<ToggleGroup.Item value="system">
					{#snippet child({ props })}
						<button {...props} class="seg" type="button">System</button>
					{/snippet}
				</ToggleGroup.Item>
				<ToggleGroup.Item value="light">
					{#snippet child({ props })}
						<button {...props} class="seg" type="button">Light</button>
					{/snippet}
				</ToggleGroup.Item>
				<ToggleGroup.Item value="dark">
					{#snippet child({ props })}
						<button {...props} class="seg" type="button">Dark</button>
					{/snippet}
				</ToggleGroup.Item>
			</div>
		{/snippet}
	</ToggleGroup.Root>
</div>

<style>
	.theme {
		display: flex;
		flex-direction: column;
		gap: 6px;
		padding: 4px 12px 8px;
	}

	.theme-label {
		font-size: 11px;
		font-weight: 600;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--minerva-fg-muted);
	}

	.segs {
		display: flex;
		gap: 2px;
		padding: 3px;
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius-pill);
		background: color-mix(in oklch, var(--minerva-fg) 4%, transparent);
	}

	.seg {
		flex: 1;
		padding: 5px 0;
		border-radius: var(--minerva-radius-pill);
		font-size: 12px;
		font-weight: 600;
		color: var(--minerva-fg-muted);
		text-align: center;
		white-space: nowrap;
	}

	.seg:hover {
		color: var(--minerva-fg);
	}

	.seg[data-state='on'] {
		background: var(--minerva-fg);
		color: var(--minerva-surface);
	}
</style>
