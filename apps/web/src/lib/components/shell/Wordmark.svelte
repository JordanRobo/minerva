<script lang="ts">
	let { big = false }: { big?: boolean } = $props();
</script>

<!-- The wordmark is the official artwork from /static (path-based, so it can't
     drift from the brand — a text rendering once gained a stray i: "Minervia").
     html.dark swaps in the reversed variant. -->
<span class="brand" class:big={big} aria-label="Minerva">
	<img class="wm wm-light" src="/wordmark.svg" alt="" />
	<img class="wm wm-dark" src="/wordmark-reversed.svg" alt="" />
</span>

<style>
	.brand {
		font-size: 21px;
		line-height: 1;
		color: inherit;
	}

	/* The bare pre-sign-in layout uses the 28px wordmark from the
	   prototype's auth frame. */
	.brand.big {
		font-size: 28px;
	}

	/* The artwork fills its viewBox, so em sizing tracks the mark's height
	   (~0.7em) at every size. */
	.wm {
		display: block;
		height: 0.7em;
		width: auto;
	}

	.wm-dark {
		display: none;
	}

	:global(html.dark) .wm-light {
		display: none;
	}

	:global(html.dark) .wm-dark {
		display: block;
	}
</style>
