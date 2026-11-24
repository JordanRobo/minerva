<script lang="ts">
	import { Popover, Separator } from 'bits-ui';
	import Icon from '$lib/components/icons/Icon.svelte';
	import { roleLabel } from '$lib/nav';
	import type { CurrentUser } from '$lib/server/api';
	import Wordmark from './Wordmark.svelte';

	// The ink header bar at every width: the wordmark on the left, the
	// account control on the right — the user chip (a Bits UI Popover) on
	// desktop, the avatar button that opens the mobile sheet below 900px.
	let {
		user,
		initials,
		signOutError,
		onOpenSheet,
		onSignOut
	}: {
		user: CurrentUser;
		initials: string;
		signOutError: string | null;
		onOpenSheet: () => void;
		onSignOut: () => void;
	} = $props();

	const name = $derived(user.display_name || user.email);
</script>

<header class="header">
	<Wordmark ink />

	<!-- Desktop user menu: a Bits UI Popover (D18), deliberately not a
	     DropdownMenu — the panel holds one action, so it keeps disclosure
	     semantics (aria-expanded on the trigger) rather than role="menu". The
	     primitive brings Escape/outside-click closing and focus return to the
	     trigger; trapFocus is off because the old disclosure never trapped. -->
	<div class="chip-wrap">
		<Popover.Root>
			<Popover.Trigger>
				{#snippet child({ props })}
					<button class="userchip" {...props}>
						<span class="avatar" aria-hidden="true">{initials}</span>
						<span class="uchip-text">
							<span class="uchip-name">{name}</span>
							<span class="uchip-role">{roleLabel(user.role)}</span>
						</span>
					</button>
				{/snippet}
			</Popover.Trigger>
			<Popover.Content side="bottom" align="end" sideOffset={8} trapFocus={false}>
				{#snippet child({ props, wrapperProps })}
					<div {...wrapperProps}>
						<div class="usermenu" {...props}>
							<div class="um-head">
								<p class="um-name">{name}</p>
								<p class="um-email">{user.email}</p>
								<p class="um-role">{roleLabel(user.role)}</p>
							</div>
							<!-- Bits UI Separator (D18): replaces the <hr>; the child
						     snippet keeps .rule in this component's scope. -->
							<Separator.Root>
								{#snippet child({ props })}
									<div {...props} class="rule"></div>
								{/snippet}
							</Separator.Root>
							<button class="um-item" type="button" onclick={onSignOut}>
								<Icon name="signout" />Sign out
							</button>
							{#if signOutError}
								<p class="um-error" role="alert">{signOutError}</p>
							{/if}
						</div>
					</div>
				{/snippet}
			</Popover.Content>
		</Popover.Root>
	</div>

	<!-- Below 900px the chip gives way to the avatar button that opens the
	     bottom sheet (UserSheet). -->
	<button class="avatar-btn" type="button" aria-label="Account menu" onclick={onOpenSheet}>
		<span class="avatar" aria-hidden="true">{initials}</span>
	</button>
</header>

<style>
	/* The ink header bar: dark in both modes, so the page's light/dark state
	   is a property of the content, never of the chrome. */
	.header {
		flex: 0 0 auto;
		height: var(--minerva-shell-header-h);
		display: flex;
		align-items: center;
		gap: var(--minerva-space-4);
		padding: 0 var(--minerva-space-6);
		background: var(--minerva-rail-bg);
		color: var(--minerva-rail-fg);
	}

	.chip-wrap {
		margin-left: auto;
		position: relative;
	}

	.userchip {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 4px 8px;
		border-radius: 10px;
		text-align: left;
	}

	.userchip:hover {
		background: color-mix(in oklch, var(--minerva-rail-fg) 10%, transparent);
	}

	.avatar {
		width: 30px;
		height: 30px;
		flex: 0 0 auto;
		border-radius: 50%;
		display: grid;
		place-items: center;
		border: var(--minerva-border-w) solid var(--minerva-rail-border);
		background: color-mix(in oklch, var(--minerva-rail-fg) 10%, transparent);
		font-size: 11px;
		font-weight: 600;
		color: var(--minerva-rail-fg);
	}

	.uchip-text {
		min-width: 0;
	}

	.uchip-name {
		display: block;
		font-size: 13px;
		font-weight: 500;
		line-height: 1.25;
		color: var(--minerva-rail-fg);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.uchip-role {
		display: block;
		font-size: 10px;
		line-height: 1.25;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--minerva-rail-fg-muted);
	}

	/* Placed by Bits UI floating-ui (side="bottom" align="end"); the wrapper
	   inherits this z-index from the content's computed style. */
	.usermenu {
		width: 240px;
		z-index: 40;
		background: var(--minerva-surface);
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
		box-shadow: 0 12px 32px color-mix(in oklch, var(--minerva-fg) 14%, transparent);
		padding: var(--minerva-space-2);
	}

	.um-head {
		padding: 10px 12px 8px;
	}

	.um-name {
		font-size: 15px;
		font-weight: 600;
		color: var(--minerva-fg);
		margin: 0;
	}

	.um-email {
		font-size: 13px;
		color: var(--minerva-fg-muted);
		margin: 0;
	}

	.um-role {
		font-size: 12px;
		color: var(--minerva-fg-muted);
		margin: 2px 0 0;
	}

	.rule {
		border: 0;
		border-top: var(--minerva-border-w) solid var(--minerva-border);
		margin: 8px 4px;
	}

	.um-item {
		width: 100%;
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 9px 12px;
		border-radius: 8px;
		font-size: 14px;
		color: var(--minerva-fg);
		text-align: left;
	}

	.um-item:hover {
		background: color-mix(in oklch, var(--minerva-fg) 6%, transparent);
	}

	.um-item :global(svg) {
		color: var(--minerva-fg-muted);
	}

	.um-error {
		font-size: 13px;
		color: var(--minerva-error-text);
		padding: 8px 12px 4px;
		margin: 0;
	}

	.avatar-btn {
		margin-left: auto;
		width: var(--minerva-control-h);
		height: var(--minerva-control-h);
		display: grid;
		place-items: center;
		border-radius: 50%;
	}

	/* The base focus ring is the accent — ink on light, which would be
	   invisible on the ink bar; paper reads in both modes. */
	.userchip:focus-visible,
	.avatar-btn:focus-visible {
		outline-color: var(--minerva-rail-fg);
	}

	.avatar-btn:hover {
		background: color-mix(in oklch, var(--minerva-rail-fg) 10%, transparent);
	}

	@media (max-width: 899.98px) {
		.chip-wrap {
			display: none;
		}
	}

	@media (min-width: 900px) {
		.avatar-btn {
			display: none;
		}
	}
</style>
