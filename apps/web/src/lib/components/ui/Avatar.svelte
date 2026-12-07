<script lang="ts">
	// The person mark (audit A5): initials in a solid accent circle, on-accent
	// ink, mono — the avatar form of DESIGN.md's round geometry. Decorative by
	// default: wherever it sits the name beside it (or the consumer's own
	// label, passed through `rest`) carries the meaning. Deactivated styling
	// is undecided; the mark renders the same for now.
	let {
		name,
		size = 24,
		...rest
	}: { name: string; size?: 24 | 30 } & Record<string, unknown> = $props();

	const initials = $derived.by(() => {
		const src = name.trim();
		const parts = src.split(/\s+/).filter(Boolean);
		if (parts.length >= 2) return (parts[0][0] + parts[parts.length - 1][0]).toUpperCase();
		return src.slice(0, 2).toUpperCase();
	});
</script>

<span class="avatar" data-size={size} aria-hidden="true" {...rest}>{initials}</span>

<style>
	.avatar {
		flex: 0 0 auto;
		border-radius: 50%;
		display: grid;
		place-items: center;
		background: var(--minerva-accent);
		color: var(--minerva-on-accent);
		font-family: var(--minerva-font-figures);
		font-weight: 500;
		user-select: none;
	}

	.avatar[data-size='24'] {
		width: 24px;
		height: 24px;
		font-size: 10px;
	}

	.avatar[data-size='30'] {
		width: 30px;
		height: 30px;
		font-size: 12px;
	}
</style>
