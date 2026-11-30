<script lang="ts">
	let {
		value = $bindable(''),
		rows = 4,
		ref = $bindable(null),
		...rest
	}: { value?: string; rows?: number; ref?: HTMLTextAreaElement | null } & Record<string, unknown> = $props();
</script>

<textarea class="textarea" {rows} bind:value bind:this={ref} {...rest}></textarea>

<style>
	/* Mirrors Input's .input (the old app-shell prototype), tokens only. */
	.textarea {
		width: 100%;
		min-height: var(--minerva-control-h);
		padding: 10px 14px;
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
		background: var(--minerva-surface);
		color: var(--minerva-fg);
		font-family: inherit;
		font-size: 15px;
		resize: vertical;
	}

	.textarea::placeholder {
		color: var(--minerva-fg-muted);
	}

	.textarea:focus {
		outline: 2px solid var(--minerva-accent);
		border-color: var(--minerva-accent);
	}

	.textarea[aria-invalid='true'] {
		border-color: var(--minerva-accent);
	}
</style>
