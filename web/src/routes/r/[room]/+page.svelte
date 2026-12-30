<script lang="ts">
	import again from '@phosphor-icons/core/assets/duotone/arrow-counter-clockwise-duotone.svg?raw';
	import chat from '@phosphor-icons/core/assets/duotone/chat-duotone.svg?raw';
	import dots from '@phosphor-icons/core/assets/duotone/dots-three-outline-duotone.svg?raw';
	import mic from '@phosphor-icons/core/assets/duotone/microphone-duotone.svg?raw';
	import micOff from '@phosphor-icons/core/assets/duotone/microphone-slash-duotone.svg?raw';
	import pause from '@phosphor-icons/core/assets/duotone/pause-duotone.svg?raw';
	import pen from '@phosphor-icons/core/assets/duotone/pencil-simple-duotone.svg?raw';
	import play from '@phosphor-icons/core/assets/duotone/play-duotone.svg?raw';
	import leave from '@phosphor-icons/core/assets/duotone/phone-disconnect-duotone.svg?raw';
	import speaker from '@phosphor-icons/core/assets/duotone/speaker-high-duotone.svg?raw';
	import speakerOff from '@phosphor-icons/core/assets/duotone/speaker-slash-duotone.svg?raw';
	import camera from '@phosphor-icons/core/assets/duotone/video-camera-duotone.svg?raw';
	import cameraOff from '@phosphor-icons/core/assets/duotone/video-camera-slash-duotone.svg?raw';
	import { flushSync, untrack } from 'svelte';
	import { Call, type Message, type Stage } from '#lib/call.svelte.ts';
	import Block from '#lib/Block.svelte';
	import Brand from '#lib/Brand.svelte';
	import Chat from '#lib/Chat.svelte';
	import Close from '#lib/Close.svelte';
	import { chatBlocks } from '#lib/chat-format.ts';
	import { color } from '#lib/color.ts';
	import { COLORS } from '#lib/draw.ts';
	import Drawing from '#lib/Drawing.svelte';
	import Float from '#lib/Float.svelte';
	import Front from '#lib/Front.svelte';
	import Icon from '#lib/Icon.svelte';
	import { beside, people, SHOWN, withShare } from '#lib/layout.ts';
	import { keyIn } from '#lib/link.ts';
	import Copy from '#lib/Copy.svelte';
	import Check from '#lib/Check.svelte';
	import Devices from '#lib/Devices.svelte';
	import Invite from '#lib/Invite.svelte';
	import Paste from '#lib/Paste.svelte';
	import Plate from '#lib/Plate.svelte';
	import Record from '#lib/Record.svelte';
	import { load } from '#lib/rules.ts';
	import rules from '#lib/rules.wasm?url&no-inline';
	import Share from '#lib/Share.svelte';
	import Signs from '#lib/Signs.svelte';
	import Start from '#lib/Start.svelte';
	import Tile from '#lib/Tile.svelte';
	import Tools from '#lib/Tools.svelte';
	import Unheard from '#lib/Unheard.svelte';
	import Words from '#lib/Words.svelte';
	import type { PageProps } from './$types';

	let { params }: PageProps = $props();

	let hash = $state(location.hash);
	const key = $derived(keyIn(hash));
	// A different link in the same tab is a different call.
	const call = $derived(key ? new Call(params.room, key) : undefined);
	$effect(() => {
		const now = call;
		// Only another link starts over, not what the call goes through.
		if (now?.supported) untrack(() => now.prepare());
		const look = () => now?.findDevices();
		navigator.mediaDevices?.addEventListener('devicechange', look);
		// Whoever waits at a locked call sees it open.
		const watch = setInterval(() => document.hidden || now?.look(), 10_000);
		return () => {
			clearInterval(watch);
			navigator.mediaDevices?.removeEventListener('devicechange', look);
			now?.close();
			chatting = false;
			draft = '';
			staged = undefined;
			offering = false;
		};
	});

	/**
	 * What the call is at, as the page shows it: a moment behind when we go in, so that the browser
	 * can carry our picture from the door to its place in the call, instead of one page cutting to another.
	 */
	let stage = $state.raw<Stage | undefined>(untrack(() => call?.stage));
	const carries = () => 'startViewTransition' in document && !document.hidden && !matchMedia('(prefers-reduced-motion: reduce)').matches;
	$effect.pre(() => {
		const next = call?.stage;
		const was = untrack(() => stage);
		if (!was || was.at === 'call' || next?.at !== 'call' || !carries()) return void (stage = next);
		document.startViewTransition(() => {
			stage = call?.stage;
			flushSync();
		});
	});

	const waiting = $derived(call?.stage.at === 'waiting');
	/** Waiting this long, whoever lets people in is probably not looking. */
	let unanswered = $state(false);
	$effect(() => {
		if (!waiting) return;
		const later = setTimeout(() => (unanswered = true), 20_000);
		return () => {
			clearTimeout(later);
			unanswered = false;
		};
	});
	/** Through whatever the phone has to reach them with. */
	const tell = () => navigator.share({ text: `${name.trim()} is waiting to be let into the call`, url: location.href }).catch(() => {});
	/** The browser inside another app, where a camera and a microphone are often not to be had. */
	const embedded = /Instagram|FBAN|FBAV|FB_IAB|Messenger|MicroMessenger|Line\/|TikTok|musical_ly|Snapchat/.test(navigator.userAgent);
	/** Whether we have to be let in. */
	const asks = $derived(call?.waits && !call.hosting);

	const inCall = $derived(call?.stage.at === 'call');
	$effect(() => {
		if (!inCall) return;
		let lock: Promise<WakeLockSentinel | void> | undefined;
		// Keeps the screen on. The browser lets go of it whenever the page is hidden.
		const hold = () => {
			if (!document.hidden) lock = navigator.wakeLock?.request('screen').catch(console.error);
		};
		hold();
		document.addEventListener('visibilitychange', hold);
		return () => {
			document.removeEventListener('visibilitychange', hold);
			lock?.then((held) => held?.release());
		};
	});

	/** Once we are in and everyone has their place, a place that changes is moved to, not jumped to. */
	let settled = $state(false);
	$effect(() => {
		if (!inCall) return;
		const later = setTimeout(() => (settled = true), 700);
		return () => {
			clearTimeout(later);
			settled = false;
		};
	});
	/** But a window that is pulled at is kept up with. */
	let sizing = $state(false);
	let sized: ReturnType<typeof setTimeout>;
	function resized() {
		sizing = true;
		clearTimeout(sized);
		sized = setTimeout(() => (sizing = false), 200);
	}

	let chatting = $state(false);
	let toolMenu = $state<'ink'>();
	const tooling = $derived(!!call?.tooling && !!call.shown);
	/** They have their row. Not while the line that brought them is drawn: the screen it is on would move under it. */
	let tooled = $state(false);
	/** What they are writing. It stays when the chat is closed. */
	let draft = $state('');
	let staged = $state<File>();
	let offering = $state(false);
	let read = $state(0);
	const unread = $derived((call?.written ?? 0) - read);
	$effect(() => {
		// Another call's, or on show.
		const written = call?.written ?? 0;
		if (chatting || !written) read = written;
		if (call?.stage.at === 'over') { chatting = false; staged = undefined; offering = false; }
	});

	/** Fetched once we're in, so joining doesn't wait for them. Without them messages stay as written. */
	let ruled = $state(false);
	$effect(() => {
		if (!ruled && call?.stage.at === 'call') load(fetch(rules)).then(() => (ruled = true), () => {});
	});

	/** We talk while muted, and are told how to be heard. */
	let unheard = $state(false);

	/** The last thing written while the chat is closed, for a moment. */
	let news = $state<Message>();
	$effect(() => {
		const last = unread > 0 && call?.stage.at === 'call' ? untrack(() => call.messages.at(-1)) : undefined;
		news = last?.id ? last : undefined;
		const timer = setTimeout(() => (news = undefined), 4000);
		return () => clearTimeout(timer);
	});
	const line = $derived.by(() => {
		if (news?.file) return news.file.name;
		const first = news?.text.split('\n')[0] ?? '';
		return ruled ? chatBlocks(first).flatMap((block) => (block.kind === 'list' ? block.items.flat() : block.runs)).map(({ text }) => text).join('') : first;
	});

	let name = $state(localStorage.getItem('name') ?? '');
	/** How tall what is filled in at the door is. What is said while waiting takes its place and no more room, so nothing above moves. */
	let asked = $state(0);
	let wide = $state(1100);
	let size = $state({ w: 0, h: 0 });
	/** A phone held upright: one row of what is pressed most, and the rest behind one button. */
	const thumb = $derived(wide <= 560);
	let more = $state(false);
	/** A window too narrow for the bar's three parts side by side at their full width. */
	const narrow = $derived(wide <= (call?.sharing ? 1000 : 800));
	/** Still one row there, and with pictures alone where the words would not fit beside each other. */
	const row = $derived(narrow && !thumb);
	const terse = $derived(row && (!!call?.sharing || !!call?.shown || wide < 720));
	$effect(() => {
		if (!thumb || call?.stage.at !== 'call') more = false;
	});
	const places = $derived(call?.shown ? beside(size.w, size.h, 1) - 1 : SHOWN);
	$effect(() => {
		if (call) call.places = places;
	});
	/** The others who have a place, then us. */
	const others = $derived(Math.min(call?.others.length ?? 0, places));
	const seats = $derived.by(() => {
		const boxes = call?.shown
			? withShare(others + 1, size.w, size.h, 1).slice(1)
			: people(others, size.w, size.h, 1);
		return boxes.map((box, i) => ({ ...box, person: i < others ? call?.others[i] : undefined }));
	});
	/** Which way everyone's eyes go: to whoever talks, whose own go straight ahead. As in the app. */
	const eyes = $derived.by(() => {
		const talks = seats.find(({ person }) => (person?.id ?? 'us') === call?.talker);
		return seats.map((seat) => {
			if (!talks) return { x: 0, y: 0 };
			const x = talks.x + talks.w / 2 - seat.x - seat.w / 2;
			const y = talks.y + talks.h / 2 - seat.y - seat.h / 2;
			const far = Math.hypot(x, y) + 80;
			return { x: x / far, y: y / far };
		});
	});
	const screen = $derived(withShare(seats.length, size.w, size.h, 1)[0]);
	const waits = $derived(call?.waiting.length ? `${call.waiting.length === 1 ? `${call.waiting[0].name} is` : `${call.waiting.length} people are`} waiting` : '');
	const word = $derived(
		// Side by side: neither may hide the other.
		(call?.failed && waits ? `${waits}. ${call.failed}` : call?.failed) ??
			call?.mismatch ??
			(call?.sharePaused
				? 'paused'
				: waits
					? waits
				: call?.promoted
					? "you're a co-host now"
				: call?.weak
					? 'your connection is weak'
					: call?.sharing
						? "you're sharing"
					: call?.sharer
						? `${call.sharer.name} is sharing`
						: call?.shut
							? 'locked'
							: '')
	);

	/** Whether that is to be seen elsewhere too. */
	const shown = $derived(!call?.failed && !call?.mismatch && !call?.sharePaused && !call?.waiting.length && !call?.promoted && !call?.weak && !!(call?.sharing || call?.sharer || call?.shut));

	const onMac = navigator.platform.startsWith('Mac') && navigator.maxTouchPoints === 0;
	const inApp = $derived(`aerogel://${location.host}/r/${params.room}${hash}`);

	/** Whether space means something where it was pressed: in a message, or on a button reached by keyboard. */
	function wanted({ target, isComposing, keyCode }: KeyboardEvent) {
		if (target instanceof HTMLTextAreaElement) return !!target.value || isComposing || keyCode === 229;
		if (target instanceof HTMLInputElement) return !!target.value;
		return target instanceof HTMLElement && target.matches('button, a, summary');
	}

	/** A click leaves the keyboard where it was: in the message, or free for space to talk. */
	function stay(event: MouseEvent) {
		if ((event.target as Element).closest('button, a, .tools')) event.preventDefault();
	}

	function focus(element: HTMLElement) {
		element.focus();
	}

	/** Not on a phone, where it would bring up the keyboard. */
	function focusName(input: HTMLInputElement) {
		if (matchMedia('(pointer: fine)').matches) input.focus();
	}

	/** A file that misses the chat would open in place of the call. */
	function keep(event: DragEvent) {
		if (event.dataTransfer?.types.includes('Files')) event.preventDefault();
	}

	/** Does what the key does. The same as the app's usual ones. */
	function shortcut(call: Call, { key, code, metaKey, ctrlKey, altKey, shiftKey, repeat, target, isComposing }: KeyboardEvent) {
		if (altKey || shiftKey || isComposing) return false;
		if (onMac ? metaKey && !ctrlKey : ctrlKey && !metaKey) {
			if (code === 'KeyD' && call.mic) return repeat || (call.toggleMic(), true);
			if (code === 'KeyE' && call.camera) return repeat || (call.toggleCamera(), true);
		}
		const types = target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
		if (!call.tooling || types) return false;
		if (metaKey || ctrlKey) return key === 'z' && (call.undo(), true);
		const act = {
			p: () => call.use('pen'),
			l: () => (call.laser = true),
			h: () => call.use('marker'),
			a: () => call.use('arrow'),
			r: () => call.use('box'),
			t: () => call.use('text'),
			e: () => call.use('eraser'),
			c: () => call.choose({ color: (call.color + 1) % COLORS.length }),
			'[': () => call.resize(-1),
			']': () => call.resize(1),
			x: () => call.clear()
		}[key.toLowerCase()];
		if (!repeat) act?.();
		return !!act;
	}

	function press(event: KeyboardEvent) {
		// Held since before the button had the keyboard, so it isn't meant for it.
		if (event.repeat && event.target instanceof HTMLButtonElement) event.preventDefault();
		// macOS keeps the release of space to itself while cmd is held.
		if (event.key === 'Meta') call?.talk(false);
		// What a button opened closes first, by itself.
		if (event.key === 'Escape' && !event.isComposing && !document.querySelector(':popover-open')) {
			if (more) more = false;
			else if (toolMenu) toolMenu = undefined;
			else if (tooling) call?.putDown();
			else chatting = false;
		}
		if (call?.stage.at === 'call' && shortcut(call, event)) return event.preventDefault();
		if (event.code !== 'Space' || call?.stage.at !== 'call') return;
		if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
		if (!call.held && wanted(event)) return;
		event.preventDefault();
		if (!event.repeat) call.talk(true);
	}

	function release(event: KeyboardEvent) {
		if (event.code !== 'Space' || call?.stage.at !== 'call') return;
		// A button is pressed when space comes up.
		if (!wanted(event)) event.preventDefault();
		call.talk(false);
	}

	/** They pressed join with no name. Said in our words, not the browser's. */
	let nameless = $state(false);

	function join(event: SubmitEvent) {
		event.preventDefault();
		nameless = !name.trim();
		if (nameless) return (event.currentTarget as HTMLFormElement).querySelector('input')!.focus();
		localStorage.setItem('name', name.trim());
		call?.join(name.trim());
	}
</script>

<svelte:head><title>{unread > 0 ? `(${unread}) aerogel` : 'aerogel'}</title></svelte:head>
<svelte:window
	bind:innerWidth={wide}
	onhashchange={() => (hash = location.hash)}
	onresize={resized}
	onmousedown={stay}
	onpointerdown={(event) => { if (more && !(event.target as Element).closest('.buttons, .rest, [popover]')) more = false; }}
	onkeydown={press}
	onkeyup={release}
	onpagehide={() => call?.park()}
	onfocus={() => call?.look()}
	onblur={() => call?.talk(false)}
	ondragover={keep}
	ondrop={keep}
/>

{#snippet words()}{#if call}<Words {call} most={1} />{/if}{/snippet}

{#snippet talks(call: Call)}
	<span class="switch mic">
	<button type="button" class={{ off: !call.micOn && !(call.starting && !call.mic), talking: call.held }} disabled={!call.mic && call.starting} onclick={() => (call.mic ? call.toggleMic() : call.retry())}>
		<Icon svg={call.micOn ? mic : micOff} />
		{!call.mic ? (call.starting ? 'starting' : 'no mic') : !call.micOn ? 'unmute' : call.held ? 'talking' : 'mute'}
	</button>
	<Devices {call} label="microphone and speaker" kinds={['audioinput', 'audiooutput']} />
	</span>
{/snippet}

{#snippet switches(call: Call)}
	{@render talks(call)}
	<span class="switch">
	<button
		type="button"
		class={{ off: !call.cameraOn && !(call.starting && !call.camera) }}
		disabled={!call.camera && call.starting}
		onclick={() => (call.camera ? call.toggleCamera() : call.retry())}
	>
		<Icon svg={call.cameraOn ? camera : cameraOff} />
		{!call.camera ? (call.starting ? 'starting' : 'no camera') : call.cameraOn ? 'stop camera' : 'start camera'}
	</button>
	<Devices {call} label="camera" kinds={['videoinput']} />
	</span>
{/snippet}

{#snippet rest(call: Call)}
	{#if call.others.length > others}
		<button class="more" title="show the others" onclick={() => call.turn()}>+{call.others.length - others} more</button>
	{/if}
	<Float {call} button />
	<Invite {call} within={size.w} />
{/snippet}

{#snippet writes()}
	<span class="holds">
	<span role="status">{#if news}<Plate><b style:color="{color(news.tint)}">{news.name}</b><span class="line">{line}</span></Plate>{/if}</span>
	<button class={{ on: chatting }} aria-expanded={chatting} onclick={() => (chatting = !chatting)}>
		<!-- In place of the icon, so nothing beside it moves. -->
		{#if unread > 0}<span class="count">{unread > 9 ? '9+' : unread}</span>{:else}<Icon svg={chat} />{/if}
		<span class="longest" data-longest="chat">chat</span>
	</button>
	</span>
{/snippet}

{#if !call}
	<Front title="this link is cut off" detail="the end of it is missing. copy the whole link and paste it here." scene="cut">
		<Paste label="the whole link" />
	</Front>
{:else if !call.supported}
	<Front title="this browser can't join" detail={embedded ? "you're inside another app. open the link in your own browser." : "it's too old to keep your call private. try a newer chrome or safari."} scene="left">
		<div class="acts">
			<Copy link={location.href} main word />
		</div>
	</Front>
{:else if stage?.at === 'over'}
	<Front title={stage.title} detail={stage.detail} scene={stage.scene}>
		<div class="acts">
			{#if !stage.out}
				<!-- The button that had the focus is gone. -->
				<button class="main rejoin" {@attach focus} aria-describedby="said" onclick={() => call.again(name.trim())}><Icon svg={again} /> rejoin</button>
			{/if}
			<Start main={stage.out} />
		</div>
	</Front>
{:else if stage?.at === 'call'}
	<main class="call">
		<Record {call} />
		<Float {call} />
		<div class={['middle', { chatting, showing: call.shown }]}>
		<div class={['stage', { moves: settled && !sizing }]} bind:clientWidth={size.w} bind:clientHeight={size.h}>
			{#if call.shown}
				<div class="place" style:width="{screen.w}px" style:height="{screen.h}px">
					<Tile video={call.shown.track} glimpse={call.shown.glimpse} sharer={call.sharing ? undefined : call.sharer?.name} words={call.captioned ? words : undefined}>
						{#snippet over(w, h)}
							{#key call.shown?.id}
								<Drawing
									{w}
									{h}
									strokes={call.strokes.filter((stroke) => stroke.on === call.shown?.id)}
									open={call.tooling}
									look={call.ink}
									tool={call.laser ? 'pen' : call.pick.tool}
									ours={call.ours}
									resize={(by) => call.resize(by)}
									write={(point, text) => call.write(point, text)}
									erase={(marks) => call.erase(marks)}
									draw={(point) => {
										if (!call.tooling) tooled = false;
										call.tooling = true;
										call.draw(point);
									}}
									lift={() => {
										tooled = true;
										call.lift();
									}}
								/>
							{/key}
						{/snippet}
					</Tile>
				</div>
			{/if}
			{#each seats as { x, y, w, h, person }, i (person?.id ?? 'us')}
				<div
					class={['place', 'seat', { corner: !person && seats.length === 2 && w <= size.w / 2 && !call.shown }]}
					style:width="{w}px"
					style:height="{h}px"
					style:translate="{x}px {y}px"
					style:view-transition-name={person ? undefined : 'me'}
				>
					{#if person}
						<Tile
							name={person.name}
							video={person.video}
							away={person.away}
							off={person.off}
							muted={person.muted}
							weak={person.weak}
							talking={person.talking}
							voice={person.voice}
							tint={person.tint}
							host={person.host}
							sign={person.sign}
							rank={person.rank}
							eyes={eyes[i]}
							remove={call.hosting ? () => call.remove(person) : undefined}
							unshare={call.hosting && person.screen ? () => call.stopShare(person) : undefined}
							locks={!call.shut}
							helps={person.helps}
							cohost={() => call.cohost(person)}
						/>
					{:else}
						<Tile
							name="you"
							mirrored
							video={call.cameraOn ? call.camera : undefined}
							away={call.heldBack}
							off={!call.cameraOn}
							muted={!call.micOn}
							talking={call.talking}
							voice={call.voice}
							host={call.hosting}
							sign={call.signed.sign}
							rank={call.signed.rank}
							eyes={eyes[i]}
						/>
					{/if}
				</div>
			{/each}
			{#if !call.shown}
				<div class={['said', { higher: seats.length === 2 && size.w < 900 }]}><Words {call} most={2} /></div>
			{/if}
			{#if stage.back && !call.others.length && !call.aloneClosed && !call.inviting && !call.waiting.length}
				<div class={['alone', { higher: call.shown }]}>
					<div>
						<h1>{call.met ? 'everyone left' : "you're the only one here"}</h1>
						<p>{call.shut ? 'the call is locked, so nobody new can join.' : 'send someone the link. it opens in any browser.'}</p>
					</div>
					<div class="acts">
						{#if !call.shut}
							<Copy link={location.href} main word />
						{/if}
						<Close onclick={() => (call.aloneClosed = true)} />
					</div>
				</div>
			{/if}
		</div>
		{#if chatting}
			<Chat bind:draft bind:staged bind:offering messages={call.messages} ready={stage.back} {ruled}
				attachmentsReady={call.attachmentsReady}
				say={(text) => call.say(text)}
				offer={(file) => call.offer(file)}
				download={(message) => call.download(message)}
				cancel={(message) => call.cancel(message)}
				close={() => (chatting = false)} />
		{/if}
		</div>
		<Record {call} ask />
		{#if tooling && tooled}<Tools {call} bind:menu={toolMenu} />{/if}
		<div class={['bar', { folds: narrow, row, terse, thumb, open: more }]}>
			<div class="ours">
			<span class="holds"><Unheard {call} bind:shown={unheard} />{@render switches(call)}</span>
			{#if thumb}{@render writes()}{/if}
			<!-- Always here, so screen readers notice when it starts to say something. -->
			<span class="note" role="status">
				<!-- Everyone else sees the lock and our share on their buttons, and who shares on their screen. -->
				<span class={{ loud: !stage.back || ((call.sharePaused || call.waiting.length) && !call.failed && !call.mismatch), hidden: stage.back && shown }}>
					{stage.back ? word : 'reconnecting'}
				</span>
				{#if stage.back && call.failed}<Close onclick={() => (call.failed = undefined)} />{/if}
				{#if stage.back && (!word || shown) && !call.sharing && call.mic && !call.micOn && !unheard}<span class="hint">hold space to talk</span>{/if}
			</span>
			</div>
			<div class="buttons">
			{#if call.silent}
				<button class="main" onclick={() => call.hear()}>turn on sound</button>
			{/if}
			{#if call.sharing}
				<button class={{ on: call.sharePaused }} title={call.sharePaused ? 'show it live again' : 'they keep the last picture'} disabled={call.shareChanging} onclick={() => call.pauseShare()}>
					<Icon svg={call.sharePaused ? play : pause} />
					{call.sharePaused ? 'go on' : 'pause'}
				</button>
			{/if}
			{#if call.shareSound !== undefined}
				<button class={{ off: !call.shareSound }} aria-label={call.shareSound ? 'mute its sound' : 'turn its sound on'} title={call.shareSound ? 'mute its sound' : 'turn its sound on'} onclick={() => call.muteShare()}>
					<Icon svg={call.shareSound ? speaker : speakerOff} />
					<span class="longest" data-longest="sound">sound</span>
				</button>
			{/if}
			{#if call.canShare && (call.sharing || !call.sharer)}<Share {call} within={size.w} />{/if}
			{#if call.shown}<button class={{ on: tooling }} title="draw on the screen" aria-pressed={tooling} onclick={() => {
				more = false;
				if (tooling) call.putDown();
				else call.tooling = tooled = true;
			}}><Icon svg={pen} /> <span class="longest draw" data-longest="share">draw</span></button>{/if}
			<span class="hidden" role="status">{call.raised}</span>
			<Signs {call} />
			{#if thumb}
				{@render rest(call)}
				<span class="pick">microphone and speaker <Devices {call} label="microphone and speaker" kinds={['audioinput', 'audiooutput']} /></span>
				<span class="pick">camera <Devices {call} label="camera" kinds={['videoinput']} /></span>
			{:else}{@render writes()}{/if}
			</div>
			<div class="going">
			{#if !thumb}{@render rest(call)}{/if}
			{#if thumb}
				<!-- Lit when something behind it is on, so that is seen without opening it. -->
				<button class={['rest', { on: more || !!call.hand || call.sharing || call.waiting.length > 0 }]} aria-label="more" aria-expanded={more} onclick={() => (more = !more)}><Icon svg={dots} /></button>
			{/if}
			<button class="end" onclick={() => call.leave()}><Icon svg={leave} /> leave</button>
			</div>
		</div>
	</main>
{:else}
	<main class="door">
		<header><Brand /></header>
		<h1>{waiting ? 'waiting to be let in' : call.hosting ? 'start a call' : 'join the call'}</h1>
		<!-- Whoever is inside stands on our picture and looks at us. We only know how many. -->
		<div class="inside">
			{#each { length: Math.min(call.inside, 5) }, i}
				<div class="one" style:--color={color(i + 1)} style:--i={i}><Block x={0.6 - i * 0.2} y={0.7} /></div>
			{/each}
			<p class="quiet" role="status">{#if call.crowd}<span>{call.crowd}</span>{/if}</p>
		</div>
		<div class="mirror">
			<Tile
				name={name.trim() || 'you'}
				mirrored
				video={call.cameraOn ? call.camera : undefined}
				off={!call.cameraOn && !call.starting}
				host={call.hosting}
				muted={!call.micOn}
			/>
		</div>
		<div class="switches">{@render switches(call)}</div>
		<div class="fill">
		<Check {call} />
		<!-- Inside another app there may be nothing beside the address, or no address. -->
		{#if embedded && call.missing && !call.failed}
			<p class="out" role="status">{call.missing.split('.')[0]}. you're inside another app, so open the link in your own browser to be seen and heard. <Copy link={location.href} word /></p>
		{:else}
			{#if call.failed ?? call.missing}<p class={{ quiet: !call.blocked }} role="status">{call.failed ?? call.missing}</p>{/if}
			{#if call.blocked && call.missing}<p class="quiet out">or open the link in another browser. <Copy link={location.href} word /></p>{/if}
		{/if}
		{#if waiting}
			<div class="waiting" style:--asked="{asked}px">
				<p role="status">the host can see your name. nobody can see or hear you yet.</p>
				<p class="quiet">keep this page open. there's a sound when you're in.</p>
				<!-- The button that had the focus is gone. -->
				<div class="acts">
					<button {@attach focus} onclick={() => call.stopWaiting()}>stop waiting</button>
					{#if unanswered && 'share' in navigator}<button onclick={tell}>tell them you're here</button>{/if}
				</div>
			</div>
		{:else}
		<form onsubmit={join} novalidate bind:offsetHeight={asked}>
			<label for="name">your name</label>
			<div class="row">
				<input id="name" {@attach focusName} bind:value={name} oninput={() => (nameless = false)} aria-invalid={nameless} aria-describedby="refused" required maxlength="40" pattern=".*\S.*" autocomplete="name" />
				<button class="main" disabled={stage?.at === 'joining'}>
					<span class="longest" data-longest={asks ? 'ask to join' : 'joining'}>{stage?.at === 'joining' ? 'joining' : asks ? 'ask to join' : 'join'}</span>
				</button>
			</div>
			<!-- Always there, so that nothing moves when it has something to say. -->
			<p id="refused" class="problem" role="alert">{nameless ? 'type your name first.' : stage?.at === 'door' ? stage.problem : ''}</p>
		</form>
		{/if}
		<!-- What is said while waiting reaches over it. -->
		{#if onMac}<p class="quiet" style:visibility={waiting ? 'hidden' : undefined}>have the app? <a href={inApp}>open it in aerogel</a></p>{/if}
		</div>
	</main>
{/if}

<style>
	.door {
		min-height: 100dvh;
		width: min(100%, 460px);
		margin: auto;
		padding: 64px 24px 24px;
		display: flex;
		flex-direction: column;
		justify-content: center;
		gap: 10px;
	}

	.door header {
		position: absolute;
		inset: 0 auto auto 0;
		padding: 16px 24px;
	}

	.door h1 {
		font-size: clamp(26px, 8.5vw, 34px);
		white-space: nowrap;
	}

	/* As tall with nobody in it, so nothing moves when someone comes. */
	.inside {
		display: flex;
		align-items: end;
		gap: 4px;
		height: 34px;
		margin-top: -2px;
	}

	.inside p {
		white-space: nowrap;
	}

	.one {
		align-self: start;
		height: 44px;
		overflow: hidden;
	}

	.one :global(svg) {
		height: 48px;
		transition: translate 420ms cubic-bezier(0.23, 1, 0.32, 1) calc(var(--i) * 50ms);

		@starting-style {
			translate: 0 100%;
		}
	}

	.one + p {
		margin-left: 8px;
	}

	@media (prefers-reduced-motion: reduce) {
		.one :global(svg) {
			transition: none;
		}
	}

	.inside span {
		display: block;
		transition: opacity 200ms;

		@starting-style {
			opacity: 0;
		}
	}

	/* In front of whoever stands on it. */
	.mirror {
		position: relative;
		aspect-ratio: 16 / 9;
		overflow: hidden;
		view-transition-name: me;
	}

	/*
	 * A phone held upright has room left over, and its camera's picture is upright too: ours takes the room,
	 * up to that shape. And gives it back, so that the name and the button are never off the screen.
	 */
	@media (pointer: coarse) and (max-width: 560px) {
		.door {
			height: 100dvh;
			padding-top: 52px;
		}

		.door > :not(.mirror) {
			flex: none;
		}

		.mirror {
			aspect-ratio: auto;
			flex: 1 1 calc((100vw - 48px) * 4 / 3);
			min-height: 0;
			max-height: calc((100vw - 48px) * 4 / 3);
		}

		.door .waiting {
			height: auto;
			min-height: var(--asked);
		}
	}

	.switches {
		display: flex;
		gap: 4px;
		/* Lines the first icon up with the picture. */
		margin-left: -10px;
	}

	/* What to check and fill in before going in. */
	.fill {
		display: flex;
		flex-direction: column;
		gap: 10px;
	}

	.switch {
		display: inline-flex;
	}

	/* As wide as with its longest word, so the bar holds still when it changes. */
	.mic {
		min-width: 8.1em;
	}

	form {
		display: grid;
		gap: 5px;
		margin-top: 8px;
	}

	.waiting {
		height: var(--asked);
		display: grid;
		justify-items: start;
		gap: 5px;
		margin-top: 8px;

		& button {
			margin-top: 8px;
			border: 1px solid rgb(from var(--ink) r g b / 0.4);
		}
	}

	label,
	.quiet {
		color: var(--quiet);
	}

	.row {
		display: flex;
		gap: 8px;
	}

	/* The one thing to fill in here, so it is larger than the switches. */
	.row {
		font-size: var(--head);
	}

	.row button {
		min-height: var(--high-large);
		padding: 5px 16px;
	}

	input {
		flex: 1;
		min-width: 0;
		min-height: var(--high-large);
		padding: 5px 10px;
		border: 1px solid rgb(from var(--ink) r g b / 0.4);
		border-radius: var(--corner);
		background: none;
	}

	input:user-invalid {
		border-color: var(--leave);
		outline-color: var(--leave);
	}

	/* Safari zooms the page into smaller inputs. */
	@media (pointer: coarse) {
		input {
			font-size: 16px;
		}
	}

	/* A phone on its side: our picture goes beside the rest, or the button would be off the screen. */
	@media (max-height: 460px) and (min-width: 560px) {
		.door {
			width: min(100%, 760px);
			display: grid;
			grid-template-columns: 1fr 1fr;
			align-content: center;
			gap: 6px 24px;
		}

		.mirror {
			grid-area: 1 / 1 / span 4;
			align-self: center;
		}

		.door > :not(.mirror, header) {
			grid-column: 2;
		}

		/* Our picture isn't under them. */
		.one {
			display: none;
		}

		.inside {
			height: auto;
			/* Its room before it is known who is there. */
			min-height: 1lh;
			margin: 0;

			& p {
				margin: 0;
			}
		}
	}

	/* A window with room: our picture is large and what to fill in is beside it, as in the app. */
	@media (min-width: 900px) and (min-height: 461px) {
		.door {
			width: 100%;
			display: grid;
			grid-template-columns: auto 280px;
			justify-content: center;
			align-content: center;
			gap: 10px 28px;
		}

		.door > :is(h1, .inside) {
			grid-column: 1 / -1;
		}

		/* As large as leaves the rest on the screen. */
		.mirror {
			width: min(100vw - 380px, 880px, (100dvh - 250px) * 16 / 9);
		}

		.switches {
			grid-area: 4 / 1;
		}

		.fill {
			grid-area: 3 / 2;
		}

		form {
			margin-top: 4px;
		}

		.row {
			flex-direction: column;
		}
	}

	.out {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 8px;
	}

	.out :global(button) {
		box-shadow: inset 0 0 0 1px rgb(from var(--ink) r g b / 0.4);
		color: var(--ink);
	}

	.problem {
		min-height: 1lh;
		color: var(--leave);
	}

	a {
		color: var(--ink);
	}

	.call {
		height: 100dvh;
		display: flex;
		flex-direction: column;
	}

	.middle {
		position: relative;
		display: flex;
		flex: 1;
		min-height: 0;
	}

	.stage {
		position: relative;
		flex: 1;
		min-width: 0;
		overflow: hidden;
	}

	/* A phone: everyone stays in sight above the chat. */
	@media (max-width: 640px) and (min-height: 480px) {
		.chatting {
			flex-direction: column;

			& .stage {
				flex: none;
				height: 120px;
			}

			&.showing .stage {
				height: 45%;
			}

			/* No room for them there. */
			& :is(.said, .alone) {
				display: none;
			}
		}
	}

	.place {
		position: absolute;
		inset: 0 auto auto 0;
	}

	@media (prefers-reduced-motion: no-preference) {
		/* Not the shared screen: what is drawn on it has to land where the pointer is. */
		.moves > .seat {
			transition:
				translate 320ms cubic-bezier(0.23, 1, 0.32, 1),
				width 320ms cubic-bezier(0.23, 1, 0.32, 1),
				height 320ms cubic-bezier(0.23, 1, 0.32, 1),
				opacity 240ms 80ms;

			/* Whoever is new comes in as the others make room, not squeezed under them. */
			@starting-style {
				opacity: 0;
			}
		}
	}

	.place.corner {
		z-index: 1;
		outline: 1px solid var(--base);
	}

	/* Clear of the names. */
	.said {
		position: absolute;
		inset: auto 12px 44px;
		z-index: 2;
		width: fit-content;
		max-width: 520px;
		margin-inline: auto;
		padding: 5px 8px;
		border-radius: var(--corner);
		background: var(--label);
		font-size: 16px;
		line-height: 1.35;
		pointer-events: none;
	}

	.said:not(:has(p)) {
		padding: 0;
	}

	/* And of our own picture. */
	.said.higher {
		bottom: 114px;
	}

	/* Low enough to leave our face alone, and clear of our name. */
	.alone {
		position: absolute;
		inset: auto 12px 44px;
		width: fit-content;
		margin-inline: auto;
		display: flex;
		/* On a phone the buttons go under the words, which keep their width. */
		flex-wrap: wrap;
		align-items: center;
		gap: 10px 24px;
		padding: 12px 8px 12px 16px;
		border-radius: var(--corner);
		background: var(--label);
		transition: opacity 600ms;

		@starting-style {
			opacity: 0;
		}
	}

	.acts {
		display: flex;
		gap: 4px;
	}

	/* Clear of the drawing tools too. */
	.alone.higher {
		bottom: 76px;
	}

	.alone h1 {
		font-size: var(--head);
		font-weight: 500;
		letter-spacing: 0;
	}

	/* Us at one end and leaving at the other, where they stay whatever the middle holds. */
	.bar {
		display: grid;
		grid-template-columns: 1fr auto 1fr;
		align-items: center;
		gap: 2px 8px;
		min-height: 44px;
		/* Only a second row needs it above and below. */
		padding: 6px 8px calc(6px + env(safe-area-inset-bottom));
	}

	.ours,
	.buttons,
	.going {
		display: flex;
		align-items: center;
		gap: 2px 8px;
	}

	.going {
		justify-content: end;
	}

	.bar :global(button) {
		white-space: nowrap;
	}

	@media (pointer: coarse) {
		.bar {
			padding-top: 0;
		}
	}

	.holds {
		position: relative;
		display: flex;
		gap: inherit;
	}

	/* Empty most of the time, and no gap for it then. */
	.holds > :global([role='status']) {
		display: contents;
	}

	.line {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	b {
		flex: none;
		max-width: 120px;
		overflow: hidden;
		text-overflow: ellipsis;
		font-weight: 650;
	}

	.count {
		width: 18px;
		border-radius: var(--corner);
		background: var(--ink);
		color: var(--dark);
		font-size: var(--small);
		font-weight: 600;
	}

	.longest {
		display: inline-grid;
		text-align: left;
	}

	.main .longest {
		text-align: center;
	}

	.longest::after {
		content: attr(data-longest) / '';
		height: 0;
		overflow: hidden;
		font-weight: 600;
	}

	/* In the place of share, and as wide. */
	.draw::after {
		font-weight: inherit;
	}

	.talking {
		color: var(--accent);
		font-weight: 850;
	}

	.note,
	.more {
		padding-inline: 10px;
		color: var(--quiet);
	}

	.note {
		display: flex;
		min-width: 0;
		align-items: center;
		line-height: 1.25;
	}

	.loud {
		color: var(--ink);
		font-weight: 600;
	}

	/* No space bar to hold. */
	@media (pointer: coarse) {
		.hint {
			display: none;
		}
	}

	@media (max-width: 800px) {
		.holds {
			position: static;
		}

		.bar {
			position: relative;
		}

		/* Our own picture is there. Under captions there is no room but over it. */
		.call:has(.place.corner):not(:has(.said :global(p))) :global(.plate) {
			bottom: calc(100% + 110px);
		}
	}

	/* Wider than that our own picture is still in its corner, and a message that starts at its button would reach over it. */
	@media (min-width: 801px) {
		.call:has(.place.corner) .buttons :global(.plate) {
			left: auto;
			right: 0;
		}
	}

	/* No room beside the buttons for words that come and go. */
	@media (max-width: 1060px) {
		.hint {
			display: none;
		}

		.ours {
			display: contents;
		}

		.note {
			grid-area: 1 / 1 / auto / -1;
			order: -1;
			flex-basis: 100%;
			justify-content: center;
			text-align: center;
		}

		/* Still read out by a screen reader. */
		.note:not(:has(span:not(:empty, .hint, .hidden))) {
			position: absolute;
		}
	}

	.folds {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;

		& .buttons,
		& .going {
			display: contents;
		}
	}

	/* Us at one end and leaving at the other there too, not a button alone on a second row. */
	.row {
		justify-content: space-between;

		& .buttons,
		& .going {
			display: flex;
		}
	}

	.terse {
		& :global(button:not(.arrow, .end, .main, [popover] *)) {
			min-width: var(--high);
			padding-inline: 7px;
			/* Still read out. */
			font-size: 0;
		}

		& :global(button:not(.arrow, .end, .main, [popover] *) svg),
		& .count {
			width: 17px;
			height: 17px;
			font-size: var(--small);
			line-height: 17px;
		}

		& .mic {
			min-width: 0;
		}
	}

	/* One row under a thumb. Words would not fit beside five of them, so the pictures say it. */
	.thumb {
		justify-content: space-between;
		gap: 2px;

		& :is(.ours, .holds) {
			display: contents;
		}

		& :is(.ours, .going) :global(button:not(.arrow)) {
			flex: 1 1 44px;
			min-width: 44px;
			min-height: 44px;
			max-width: 72px;
			justify-content: center;
			/* Still read out. */
			font-size: 0;
		}

		& :is(.ours, .going) :global(button svg),
		& .count {
			width: 22px;
			height: 22px;
			font-size: 14px;
			line-height: 22px;
		}

		& .switch {
			display: contents;
		}

		& .mic {
			min-width: 0;
		}

		/* Their place is behind the button for the rest. */
		& .switch > :global(.arrow) {
			display: none;
		}

		& .buttons {
			display: none;
		}

		&.open .buttons {
			position: absolute;
			inset: auto 8px calc(100% + 6px) auto;
			z-index: 2;
			display: flex;
			flex-direction: column;
			align-items: stretch;
			min-width: 200px;
			max-width: calc(100vw - 16px);
			padding: 6px;
			border: 1px solid rgb(from var(--ink) r g b / 0.25);
			border-radius: var(--corner-large);
			background: var(--base);
		}

		&.open .buttons :global(button) {
			min-height: 44px;
			justify-content: start;
		}

		&.open .buttons :global(span:has(> .arrow)) {
			display: flex;
		}

		&.open .buttons :global(span > button:not(.arrow)) {
			flex: 1;
		}

		& .pick {
			display: flex;
			align-items: center;
			justify-content: space-between;
			gap: 12px;
			padding-left: 10px;
			position: relative;
		}

		/* The whole row opens it, not only the arrow. */
		& .pick :global(.arrow)::after {
			content: '';
			position: absolute;
			inset: 0;
		}

		/* Pressed, it would shrink, and the row with it from under the finger. */
		& .pick :global(.arrow:not(:disabled):active) {
			scale: none;
		}

		& .end {
			order: 1;
		}
	}
</style>
