<script lang="ts" module>
	/** What the picture says happened. */
	export type Scene = 'whole' | 'left' | 'lost' | 'removed' | 'cut' | 'empty';
</script>

<script lang="ts">
	import { haze } from './haze.ts';

	let { scene }: { scene: Scene } = $props();

	let drawn = $state(false);

	function slab(...look: [color: number[], thin: number, thick: number, seed: number]) {
		return (canvas: HTMLCanvasElement) => {
			let timer: ReturnType<typeof setTimeout>;
			const draw = () => haze(canvas, ...look);
			draw();
			drawn = true;
			const watch = new ResizeObserver(() => {
				if (canvas.width === canvas.clientWidth) return;
				clearTimeout(timer);
				timer = setTimeout(draw, 150);
			});
			watch.observe(canvas);
			return () => {
				clearTimeout(timer);
				watch.disconnect();
			};
		};
	}
</script>

<!-- The app's icon: someone large, and you in the corner. Each is a slab of frozen smoke. -->
<div class={['picture', scene, { drawn }]} aria-hidden="true">
	<div class="slab big"><canvas {@attach slab([140, 196, 240], 0.1, 1.05, 4)}></canvas></div>
	<div class="slab small"><canvas {@attach slab([220, 228, 236], 0.5, 1.1, 11)}></canvas><span>you</span></div>
</div>

<style>
	.picture {
		position: relative;
		/* As in bundle/icon.svg. */
		aspect-ratio: 694 / 466;
	}

	/* Every scene but the first starts from the whole picture, so that you see what happened. */
	.slab {
		position: absolute;
		border-radius: clamp(5px, 0.7vw, 10px);
		transition:
			transform 800ms cubic-bezier(0.3, 1.35, 0.45, 1),
			opacity 500ms;

		@starting-style {
			transform: none;
			opacity: 1;
		}
	}

	.slab::before {
		content: '';
		position: absolute;
		inset: 0;
		border-radius: inherit;
		border: 1px solid rgb(from var(--ink) r g b / 0.28);
	}

	canvas {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		border-radius: inherit;
		clip-path: inset(0);
		transition:
			opacity 900ms cubic-bezier(0.2, 0, 0, 1),
			clip-path 700ms cubic-bezier(0.2, 0, 0, 1);
	}

	.big {
		inset: 0 14.7% 14.2% 0;
	}

	.small {
		inset: 47.2% 0 0 54.5%;
		background: var(--base);
		/* The gap around it in the icon. */
		box-shadow: 0 0 0 clamp(5px, 0.8vw, 12px) var(--base);
	}

	span {
		position: absolute;
		left: 6px;
		bottom: 6px;
		padding: 1px 6px;
		border-radius: 4px;
		background: var(--label);
		font-size: 12px;
		transition:
			color 500ms,
			background 500ms;
	}

	.whole:not(.drawn) canvas {
		opacity: 0;
	}

	.whole .small canvas {
		transition-delay: 160ms;
	}

	:is(.left, .cut, .empty) .small canvas,
	.empty .big canvas {
		opacity: 0;

		@starting-style {
			opacity: 1;
		}
	}

	:is(.left, .cut, .empty) span {
		background: none;
		color: var(--quiet);
	}

	.lost .small {
		transform: translate(9%, 13%) rotate(7deg);
	}

	.removed .small {
		transform: translate(12%, 0);
		opacity: 0;
	}

	.cut .big canvas {
		clip-path: inset(0 42% 0 0);

		@starting-style {
			clip-path: inset(0);
		}
	}

	/* Reaching for rejoin puts you back. */
	@media (hover: hover) {
		:global(.front:has(.rejoin:hover)) {
			.small {
				transform: none;
			}

			.small canvas {
				opacity: 1;
				transition-duration: 300ms;
			}

			span {
				background: var(--label);
				color: inherit;
			}
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.slab,
		canvas,
		span {
			transition: none;
		}
	}
</style>
