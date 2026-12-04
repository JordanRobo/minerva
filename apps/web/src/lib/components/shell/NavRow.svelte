<script lang="ts">
	import { adminEntry, isActive, primaryNav } from '#lib/nav';

	// The desktop navigation row under the header bar: text-only tabs on a
	// surface strip. Two nav elements keep the two landmarks (Primary and
	// Admin); the Admin entry is absent from the DOM for non-admins.
	let { pathname, isAdmin }: { pathname: string; isAdmin: boolean } = $props();
</script>

<div class="navrow">
	<nav class="tabs" aria-label="Primary">
		{#each primaryNav as item (item.href)}
			{@const active = isActive(item.href, pathname)}
			<a
				href={item.href}
				class="tab"
				class:active={active}
				class:hand-underline={active}
				aria-current={active ? 'page' : undefined}
			>
				{item.label}
			</a>
		{/each}
	</nav>

	{#if isAdmin}
		{@const active = isActive('/admin', pathname)}
		<!-- One entry; the sections live in the Admin area's own sub-nav. -->
		<nav class="tabs admin" aria-label="Admin">
			<a
				href={adminEntry.href}
				class="tab"
				class:active={active}
				class:hand-underline={active}
				aria-current={active ? 'page' : undefined}
			>
				{adminEntry.label}
			</a>
		</nav>
	{/if}
</div>

<style>
	.navrow {
		flex: 0 0 auto;
		height: var(--minerva-shell-navrow-h);
		display: flex;
		align-items: stretch;
		background: var(--minerva-surface);
		border-bottom: var(--minerva-border-w) solid var(--minerva-border);
		padding: 0 var(--minerva-space-6);
	}

	@media (max-width: 899.98px) {
		.navrow {
			display: none;
		}
	}

	.tabs {
		display: flex;
		align-items: stretch;
		gap: var(--minerva-space-7);
	}

	/* A little extra air before the Admin entry keeps it reading as its own
	   group without a label. */
	.tabs.admin {
		margin-left: var(--minerva-space-7);
	}

	.tab {
		display: flex;
		align-items: center;
		font-size: 14px;
		color: var(--minerva-fg-muted);
		transition: color var(--minerva-motion-fast) ease;
	}

	.tab:hover {
		color: var(--minerva-fg);
	}

	/* The active tab wears the hand-drawn marker in the brand green — the one
	   hand-made mark on the chrome, replacing the old hard ink underline. */
	.tab.active {
		color: var(--minerva-fg);
		font-weight: 600;
		--hu-color: var(--minerva-brand-tick);
	}
</style>
