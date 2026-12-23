<script lang="ts">
	/** `cam` is how close the camera is. `slow` moves it there, the way someone playing would. */
	let { cam, slow = false }: { cam: number; slow?: boolean } = $props();
</script>

<!-- What gets shared: a level of a game, as flat as the rest. Where it doesn't fit, the ground stays. -->
<svg viewBox="0 0 1600 1000" preserveAspectRatio="xMidYMax slice" aria-hidden="true">
	<rect width="1600" height="1000" fill="#1b3345" />
	<g class={{ slow }} style:transform="scale({cam})">
		<path d="M-2000 760H640V2200H-2000Z" fill="#0f1c27" />
		<path d="M-2000 760H640V792H-2000Z" fill="#9fdcc0" />
		<path d="M1640 760H4000V2200H1640Z" fill="#0f1c27" />
		<path d="M1640 760H4000V792H1640Z" fill="#9fdcc0" />
		<rect x="1240" y="690" width="300" height="46" rx="8" fill="#f59b86" />
		<rect x="470" y="640" width="100" height="120" fill="#eaf3fb" />
		<g fill="#121820">
			<rect x="512" y="664" width="13" height="28" rx="6" />
			<rect x="540" y="664" width="13" height="28" rx="6" />
		</g>
	</g>
</svg>

<style>
	svg {
		display: block;
		width: 100%;
		height: 100%;
	}

	g {
		transform-origin: 300px 640px;
	}

	.slow {
		transition: transform 1.4s var(--move);
	}
</style>
