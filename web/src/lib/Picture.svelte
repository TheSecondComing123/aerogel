<script lang="ts" module>
	/** What the picture says happened. */
	export type Scene = 'whole' | 'left' | 'lost' | 'removed' | 'cut' | 'empty';
</script>

<script lang="ts">
	let { scene }: { scene: Scene } = $props();
</script>

{#snippet block(top: string, front: string, side: string)}
	<g class="block">
		<path d="M180 620V590L320 470H860V480L720 620Z" fill={top} />
		<path d="M700 590H720L860 470V1200H700Z" fill={side} />
		<path d="M180 590H720V1200H180Z" fill={front} />
		<g fill="#121820">
			<rect x="416" y="664" width="72" height="142" rx="36" />
			<rect x="572" y="664" width="72" height="142" rx="36" />
		</g>
	</g>
{/snippet}

<!-- A call between two blocks of aerogel. The one in the hat is from bundle/icon.svg. -->
<div class={['picture', scene]} aria-hidden="true">
	<div class="tile big">
		<svg viewBox="70 190 1214 820">
			{@render block('#fff', '#eaf3fb', '#3d7fb8')}
			<g class="hat" fill="#121820">
				<ellipse cx="515" cy="528" rx="215" ry="58" />
				<path d="M369 253 382 519A133 36 0 0 0 648 519L661 253Z" fill="#f08a72" />
				<path d="M369 253 379 464A136 36 0 0 0 651 464L661 253Z" />
				<ellipse cx="515" cy="253" rx="146" ry="36" fill="#2b3846" />
			</g>
		</svg>
	</div>
	<div class="tile small">
		<svg viewBox="-40 340 930 704">{@render block('#c8e2f7', '#8cc4f0', '#3d7fb8')}</svg>
		<span>you</span>
	</div>
</div>

<style>
	.picture {
		--spring: cubic-bezier(0.3, 1.35, 0.45, 1);
		position: relative;
		aspect-ratio: 694 / 466;
	}

	/* Every scene but the first starts from the whole picture, so that you see what happened. */
	.tile {
		position: absolute;
		border-radius: clamp(5px, 0.7vw, 10px);
		transition:
			transform 800ms var(--spring),
			opacity 500ms;

		@starting-style {
			transform: none;
			opacity: 1;
		}
	}

	.tile::before {
		content: '';
		position: absolute;
		inset: 0;
		border-radius: inherit;
		border: 1px solid rgb(from var(--ink) r g b / 0.28);
	}

	svg {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		border-radius: inherit;
		clip-path: inset(0);
		transition: clip-path 700ms cubic-bezier(0.2, 0, 0, 1);
	}

	.big {
		inset: 0 14.7% 14.2% 0;
	}

	.big svg {
		background: #8cc4f0;
	}

	.small {
		inset: 47.2% 0 0 54.5%;
		background: var(--base);
		box-shadow: 0 0 0 clamp(5px, 0.8vw, 12px) var(--base);
	}

	.small svg {
		background: #1d384b;
	}

	/* In the drawing's own units, as are the hat's. */
	.block,
	.hat {
		transition: transform 700ms var(--spring);

		@starting-style {
			transform: none;
		}
	}

	/* They come up into the call one after the other. */
	.whole :is(.block, .hat) {
		@starting-style {
			transform: translateY(800px);
		}
	}

	.whole .small .block {
		transition-delay: 180ms;
	}

	:is(.left, .cut, .empty) .small .block,
	.empty .big .block {
		transform: translateY(620px);
		transition-timing-function: cubic-bezier(0.5, 0, 0.75, 0.4);
	}

	/* Nobody under it. */
	.empty .hat {
		transform: translateY(385px);
	}

	span {
		position: absolute;
		left: 6px;
		bottom: 6px;
		padding: 1px 6px;
		border-radius: 4px;
		background: var(--label);
		font-size: 12px;
	}

	.lost .small {
		transform: translate(9%, 13%) rotate(7deg);
	}

	.removed .small {
		transform: translate(12%, 0);
		opacity: 0;
	}

	.cut .big svg {
		clip-path: inset(0 42% 0 0);

		@starting-style {
			clip-path: inset(0);
		}
	}

	/* Reaching for rejoin puts you back. */
	@media (hover: hover) {
		:global(.front:has(.rejoin:hover)) .small,
		:global(.front:has(.rejoin:hover)) .small .block {
			transform: none;
			transition-timing-function: var(--spring);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.tile,
		svg,
		.block,
		.hat {
			transition: none;
		}
	}
</style>
