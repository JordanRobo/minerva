<!-- The hand-set mark (DESIGN.md: Hand-Set Rule): one hand-drawn pen stroke in
     ink blue that means exactly one thing — a person set this by hand. This hue
     appears nowhere else; the computed status keeps its own dot. The hidden text
     names it for assistive tech; the row tint is the page's job. Display-only, so
     custom (D18). -->
<span class="hold">
	<svg class="mark" viewBox="0 0 22 8" aria-hidden="true" focusable="false">
		<path
			d="M1.5 5.6 C 5 2.6, 8.2 6.7, 11.4 3.7 S 18 5.7, 20.5 3"
			fill="none"
			stroke="currentColor"
			stroke-width="2.4"
			stroke-linecap="round"
		/>
	</svg>
	<span class="vh">Set by hand</span>
</span>

<style>
	.hold {
		display: inline-flex;
		align-items: center;
		color: var(--minerva-manual);
	}

	.mark {
		width: 20px;
		height: 8px;
		flex: 0 0 auto;
		display: block;
	}
</style>
