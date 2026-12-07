<script lang="ts">
	import type { Status } from '#lib/server/api';
	import { statusLabel } from '#lib/status';

	// The design system's signature (DESIGN.md: Status Dot & Label): a filled
	// riso round in the status hue beside an ink small-caps label — never
	// coloured text. The dot is aria-hidden; the words carry the meaning.
	// Display-only, so custom rather than a Bits UI primitive (D18).
	let { status }: { status: Status } = $props();
</script>

<span class="status-mark">
	<span class="mark" data-status={status} aria-hidden="true"></span>
	<span class="label">{statusLabel(status)}</span>
</span>

<style>
	.status-mark {
		display: inline-flex;
		align-items: center;
		gap: var(--minerva-space-2);
	}

	/* A filled riso dot — the thermometer's round geometry. */
	.mark {
		width: 10px;
		height: 10px;
		flex: 0 0 auto;
		border-radius: var(--minerva-radius-pill);
		background: var(--minerva-status-on-track);
	}

	.mark[data-status='at_risk'] {
		background: var(--minerva-status-at-risk);
	}

	.mark[data-status='off_track'] {
		background: var(--minerva-status-off-track);
	}

	.mark[data-status='complete'] {
		background: var(--minerva-status-complete);
	}

	.label {
		font-size: 11px;
		font-weight: 600;
		line-height: 1;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--minerva-fg);
		white-space: nowrap;
	}
</style>
