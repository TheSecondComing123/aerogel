<script lang="ts">
	import share from '@phosphor-icons/core/assets/duotone/monitor-arrow-up-duotone.svg?raw';
	import type { Call } from './call.svelte.ts';
	import Icon from './Icon.svelte';

	let { call, within }: { call: Call; within: number } = $props();

	const id = $props.id();
	const off = $derived(call.shareChanging || (!call.sharing && (call.remoteSharing || !call.mayShare)));
	const why = $derived(!call.mayShare ? 'the host picks who can share' : call.sharer ? `${call.sharer.name} is sharing. one screen at a time.` : undefined);
	let button = $state<HTMLElement>();
	let menu = $state<HTMLElement>();
	let open = $state(false);
	/** Off again every time. */
	let sound = $state(false);
	function place(event: ToggleEvent) {
		open = event.newState === 'open';
		if (!open) return;
		sound = false;
		const { left, top } = button!.getBoundingClientRect();
		menu!.style.setProperty('--left', `${left}px`);
		menu!.style.setProperty('--up', `${innerHeight - top + 6}px`);
	}
</script>

{#if call.sharing || !call.canShareSound}
	<button type="button" class={{ off: call.sharing }} disabled={off} title={why} onclick={() => call.toggleShare()}>
		<Icon svg={share} />
		{call.sharing ? 'stop sharing' : 'share'}
	</button>
{:else}
	<button type="button" class={{ on: open }} bind:this={button} disabled={off} title={why} popovertarget={id}>
		<Icon svg={share} />
		share
	</button>
	<div {id} class="menu panel" style:--within="{within}px" popover bind:this={menu} onbeforetoggle={place}>
		<h2>show your screen</h2>
		<p>your browser asks what to show next.</p>
		<label>
			<input type="checkbox" bind:checked={sound} />
			<span>send its sound too<small>for a video or some music. it works when you pick a tab. muting yourself won't mute it.</small></span>
		</label>
		<button
			type="button"
			class="main"
			onclick={() => {
				menu?.hidePopover();
				call.toggleShare(sound);
			}}
		>
			choose what to show
		</button>
	</div>
{/if}

<style>
	label {
		align-items: start;
		margin-bottom: 10px;
		padding-top: 12px;
		border-top: 1px solid rgb(from var(--ink) r g b / 0.14);
	}

	input {
		margin-top: 2px;
	}

	.main {
		width: 100%;
		justify-content: center;
		margin-bottom: 6px;
	}
</style>
