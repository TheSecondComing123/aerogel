<script lang="ts">
	import { page } from '$app/state';
</script>

<svelte:head><title>aerogel</title></svelte:head>

<main class="words">
	<h1>nothing here</h1>
	<p>
		{page.status === 404
			? "that isn't a call link. ask for it again."
			: 'something broke on our side.'}
	</p>
</main>
