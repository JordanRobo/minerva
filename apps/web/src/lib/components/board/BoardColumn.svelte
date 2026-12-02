<script lang="ts">
	import { dndzone, SHADOW_ITEM_MARKER_PROPERTY_NAME, type DndEvent } from 'svelte-dnd-action';
	import { DropdownMenu } from 'bits-ui';
	import Button from '$lib/components/ui/Button.svelte';
	import Icon from '$lib/components/icons/Icon.svelte';
	import type { Task, TaskStatus } from '$lib/server/api';

	// One column of the task board (roadmap 4.1): a labelled section, its cards
	// in server order, and a "Show more" footer while pages remain. The page
	// feeds it plain values so both layout branches (the desktop grid and the
	// mobile tab panel) render the same component. Cards get a Move menu only
	// when `onmove` is provided — role gating happens in the page, and the dev
	// gallery keeps its static columns by omitting it. Drag (step 4) rides on
	// the same move path: the zone's consider/finalize events are forwarded to
	// the page, which owns the drop handling.
	let {
		label,
		status,
		id,
		tasks,
		total,
		moreBusy = false,
		moreError = null,
		onshowmore,
		moveTargets,
		onmove,
		movingIds = {},
		milestones = {},
		dragEnabled = false,
		highlightId = null,
		ondndconsider,
		ondndfinalize
	}: {
		label: string;
		status: TaskStatus;
		id: string;
		tasks: Task[];
		total: number;
		moreBusy?: boolean;
		moreError?: string | null;
		onshowmore: () => void;
		moveTargets?: { status: TaskStatus; label: string }[];
		onmove?: (task: Task, to: TaskStatus) => void;
		movingIds?: Record<string, boolean>;
		/** Milestone id → title, resolved by the page; an id missing from
		    the map renders no tag. */
		milestones?: Record<string, string>;
		dragEnabled?: boolean;
		/** Card id to mark as just-landed: ink-washes once and is the scroll
		    target after a successful move or create. */
		highlightId?: string | null;
		ondndconsider?: (e: CustomEvent<DndEvent<Task & Record<string, unknown>>>) => void;
		ondndfinalize?: (e: CustomEvent<DndEvent<Task & Record<string, unknown>>>) => void;
	} = $props();

	function fmtDate(iso: string): string {
		return new Date(`${iso}T00:00:00`).toLocaleDateString('en-GB', { day: '2-digit', month: 'short' });
	}

	// svelte-dnd-action zone: the ul's direct children are exactly the cards,
	// which is the contract this action requires. Keyboard drag mode is off by
	// design (zoneTabIndex/zoneItemTabIndex -1 + autoAriaDisabled): order inside
	// a column is server-fixed (roadmap 3.16), so the Move menu is the
	// accessible path. delayTouchStart keeps touch scrolls from starting drags.
	const dndOptions = $derived({
		items: tasks as (Task & Record<string, unknown>)[],
		type: 'board',
		flipDurationMs: 0,
		dragDisabled: !dragEnabled,
		// Columns are all one width; without this the library re-pins the clone to the shadow placeholder's rect, which is still 0x0 when configure() runs.
		morphDisabled: true,
		dropTargetStyle: {},
		dropTargetClasses: ['drop-hint'],
		zoneTabIndex: -1,
		zoneItemTabIndex: -1,
		autoAriaDisabled: true,
		delayTouchStart: true,
		transformDraggedElement: (el?: HTMLElement) => {
			if (el) el.style.borderColor = 'var(--minerva-fg)';
		}
	});

	function isShadow(t: Task): boolean {
		return SHADOW_ITEM_MARKER_PROPERTY_NAME in t;
	}
</script>

<section class="col" aria-labelledby={id}>
	<h2 id={id} class="col-head">
		<span class="label"><span class="sq" data-tone={status} aria-hidden="true"></span>{label}</span>
		<span class="fig">{total}</span>
	</h2>
	{#if tasks.length === 0}
		<p class="empty-line">Nothing here</p>
	{/if}
	<!-- Always rendered: an empty column is still a drop target while dragging. -->
	<ul class="cards" use:dndzone={dndOptions} onconsider={ondndconsider} onfinalize={ondndfinalize}>
		{#each tasks as task (task.id)}
			{@const msTitle = task.milestone_id ? milestones[task.milestone_id] : undefined}
			{#if isShadow(task)}
				<!-- The library's placeholder for the dragged card: it hides itself
				     (visibility: hidden) but keeps a card's worth of geometry. -->
				<li class="card drag-gap"></li>
			{:else}
				<li
					class="card"
					class:draggable={dragEnabled}
					class:landed={task.id === highlightId}
					data-card={task.id}
				>
					<div class="card-top">
						<!-- The card's entry to its detail page (roadmap 4.2). A plain
						     link — the Move menu stays a separate control, never nested.
						     draggable={false}: without it the browser starts a native
						     link-drag on press-and-move and steals the gesture from the
						     dndzone's pointer drag. -->
						<a class="title" href={`/tasks/${task.id}`} draggable={false}>{task.title}</a>
						{#if onmove && moveTargets}
							<!-- Bits UI DropdownMenu: the primitive owns open state, arrow/Enter
							     keyboard handling and Escape focus return to the trigger. Items use
							     onSelect (not an onclick on the delegated element), so the {...props}
							     spread order caveat does not apply. -->
							<DropdownMenu.Root>
								<DropdownMenu.Trigger disabled={!!movingIds[task.id]}>
									{#snippet child({ props })}
										<button {...props} class="move-btn" aria-label={`Move "${task.title}"`}>
											<!-- Dots, not an arrow: the arrow read as "open" while it
							     opens a menu. Dots say menu; the title owns navigation. -->
											<Icon name="dots" size={16} />
										</button>
									{/snippet}
								</DropdownMenu.Trigger>
								<DropdownMenu.Portal>
									<DropdownMenu.Content side="bottom" align="end" sideOffset={6}>
										{#snippet child({ wrapperProps, props })}
											<div {...wrapperProps}>
												<div class="move-menu" {...props}>
													{#each moveTargets as target (target.status)}
														<DropdownMenu.Item onSelect={() => onmove(task, target.status)}>
															{#snippet child({ props })}
																<button {...props} class="move-item">Move to {target.label}</button>
															{/snippet}
														</DropdownMenu.Item>
													{/each}
												</div>
											</div>
										{/snippet}
									</DropdownMenu.Content>
								</DropdownMenu.Portal>
							</DropdownMenu.Root>
						{/if}
					</div>
					{#if msTitle || task.target_date || task.assignee}
						<div class="meta">
							{#if msTitle}
								<span class="ms">
									<Icon name="milestone" size={12} />
									<span class="ms-t">{msTitle}</span>
								</span>
							{/if}
							{#if task.target_date}
								<span class="fig due">{fmtDate(task.target_date)}</span>
							{/if}
							{#if task.assignee}
								<span class="assignee"
									>{task.assignee.display_name}{task.assignee.active ? '' : ' (deactivated)'}</span
								>
							{/if}
						</div>
					{/if}
					{#if task.is_blocked && task.status !== 'done'}
						<span class="badge">
							<Icon name="lock" size={12} />
							Blocked
						</span>
					{/if}
				</li>
			{/if}
		{/each}
	</ul>
	{#if tasks.length < total}
		<div class="col-foot">
			{#if moreError}
				<p class="more-error" role="alert">{moreError}</p>
			{/if}
			<Button variant="ghost" class="board-more" disabled={moreBusy} onclick={onshowmore}>
				{moreError ? 'Try again' : moreBusy ? 'Loading…' : 'Show more'}
			</Button>
		</div>
	{/if}
</section>

<style>
	.col {
		display: flex;
		flex-direction: column;
		min-width: 0;
		background: var(--minerva-surface);
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
		box-shadow: 0 1px 3px color-mix(in oklch, var(--minerva-fg) 6%, transparent);
	}

	/* The head carries the status dot beside its small-caps label; the rule
	   under it is the poster's hairline, not the old ink spine. */
	.col-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--minerva-space-2);
		margin: 0;
		padding: 10px var(--minerva-space-3);
		border-bottom: var(--minerva-border-w) solid var(--minerva-border);
		font-size: 12px;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--minerva-fg-muted);
	}

	.col-head .label {
		display: inline-flex;
		align-items: center;
		gap: var(--minerva-space-2);
		min-width: 0;
	}

	.col-head .fig {
		font-size: 12px;
	}

	.empty-line {
		margin: 0;
		padding: var(--minerva-space-5) var(--minerva-space-3);
		font-size: 13.5px;
		color: var(--minerva-fg-muted);
	}

	.cards {
		list-style: none;
		margin: 0;
		padding: var(--minerva-space-2);
		display: flex;
		flex-direction: column;
		gap: var(--minerva-space-2);
	}

	/* An empty column stays a usable drop target while dragging. */
	.cards:empty {
		min-height: 48px;
	}

	/* The library's placeholder for the dragged card keeps card-like geometry
	   (it is visibility:hidden, so only its box matters). */
	.drag-gap {
		min-height: 64px;
	}

	/* Drop-target tint while a drag is in flight: the library adds the class
	   to every same-type zone at drag start. :global because the class is
	   applied at runtime (the library's documented requirement). */
	:global(.cards.drop-hint) {
		background: color-mix(in oklch, var(--minerva-fg) 4%, transparent);
	}

	.card {
		display: flex;
		flex-direction: column;
		gap: var(--minerva-space-1);
		padding: 10px 12px;
		background: var(--minerva-bg);
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
	}

	/* The house hover contract extended from Secondary buttons: quiet at
	   rest, the hairline tightens to full ink under the pointer and the dots
	   come up with it — the card answers before you hunt for its controls. */
	.card:hover {
		border-color: var(--minerva-fg);
	}

	.card:hover .move-btn {
		color: var(--minerva-fg);
	}

	/* The drag surface says so: grab on a movable card, grabbing mid-drag.
	   Only ever applied where drag is live (desktop, edit roles). */
	.draggable {
		cursor: grab;
		user-select: none;
	}

	.draggable:active {
		cursor: grabbing;
	}

	/* One authored moment: an ink wash marks where a card landed in a
	   server-sorted column after a move or create; the global reduced-motion
	   rule drops it instantly. */
	.landed {
		animation: card-land 700ms ease-out;
	}

	@keyframes card-land {
		from {
			background: color-mix(in oklch, var(--minerva-fg) 12%, var(--minerva-bg));
			border-color: var(--minerva-fg);
		}
	}

	.card-top {
		display: flex;
		align-items: flex-start;
		gap: var(--minerva-space-1);
	}

	.title {
		flex: 1;
		min-width: 0;
		font-size: 14.5px;
		font-weight: 500;
		line-height: 1.35;
		overflow-wrap: anywhere;
	}

	/* The title is the card's only route to the detail page — say so on hover. */
	.title:hover {
		text-decoration: underline;
		text-underline-offset: 2px;
	}

	/* The accessible move control: icon-only, named after the card. */
	.move-btn {
		width: var(--minerva-control-h);
		height: var(--minerva-control-h);
		flex: 0 0 auto;
		display: grid;
		place-items: center;
		border-radius: var(--minerva-radius);
		color: var(--minerva-fg-muted);
	}

	.move-btn:hover {
		background: color-mix(in oklch, var(--minerva-fg) 6%, transparent);
		color: var(--minerva-fg);
	}

	/* Portaled to <body> by Bits UI; the child snippet keeps these classes in
	   this component's scope (the Header user-menu pattern). */
	.move-menu {
		min-width: 190px;
		z-index: 40;
		background: var(--minerva-surface);
		border: var(--minerva-border-w) solid var(--minerva-border);
		border-radius: var(--minerva-radius);
		box-shadow: 0 12px 32px color-mix(in oklch, var(--minerva-fg) 14%, transparent);
		padding: var(--minerva-space-1);
	}

	.move-item {
		width: 100%;
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 9px 12px;
		border-radius: 8px;
		font-size: 14px;
		color: var(--minerva-fg);
		text-align: left;
	}

	.move-item[data-highlighted] {
		background: color-mix(in oklch, var(--minerva-fg) 6%, transparent);
	}

	.meta {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 2px var(--minerva-space-3);
		font-size: 13px;
		color: var(--minerva-fg-muted);
	}

	.due {
		font-size: 12.5px;
	}

	/* Milestone context tag: slate sans (never mono for prose), inheriting the
	   meta row's muted register; truncates instead of wrapping past the card. */
	.ms {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		min-width: 0;
		max-width: 100%;
	}

	.ms-t {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	/* Neutral on purpose: icon plus text, no status hue (4.1). */
	.badge {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: 12.5px;
		color: var(--minerva-fg-muted);
	}

	.col-foot {
		display: flex;
		flex-direction: column;
		gap: var(--minerva-space-1);
		padding: 0 var(--minerva-space-2) var(--minerva-space-2);
	}

	.more-error {
		margin: 0;
		padding: 0 4px;
		font-size: 13px;
		color: var(--minerva-error-text);
	}

	/* :global() because the element is rendered inside Bits UI's Button.Root —
	   scoped selectors can't reach it (Button.svelte's pattern). */
	:global(.board-more) {
		width: 100%;
	}
</style>
