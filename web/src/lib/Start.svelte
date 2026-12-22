<script lang="ts">
	import camera from '@phosphor-icons/core/assets/duotone/video-camera-duotone.svg?raw';
	import Icon from './Icon.svelte';
	import { start } from './link.ts';

	let { text = 'start a new call', main = false }: { text?: string; main?: boolean } = $props();
</script>

<button class={main ? 'main' : 'second'} onclick={start}><Icon svg={camera} /> {text}</button>
