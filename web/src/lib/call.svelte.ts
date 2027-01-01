import type { AudioCaptureOptions, ConnectionQuality, DisconnectReason, LocalAudioTrack, LocalTrack, LocalVideoTrack, Participant, RemoteTrackPublication, Room, Track } from 'livekit-client';
import { SvelteSet } from 'svelte/reactivity';
import { crowd, readDoor, shows, waits } from './door.ts';
import { forward, SHOWN } from './layout.ts';
import { visited } from './recent.ts';
import { COLORS, type Cut, Desk, DRAW, hear, isShape, type Look, type Mark, type Pen, type Point, type Said, SIZES, step, THICK, THIN, type Tool, TOOLS } from './draw.ts';
import { EVERY, hearing, Patience } from './patience.ts';
import { Consent, read as readRec, REC, type Rec, write as writeRec } from './rec.ts';
import { settledRoomUpdate, Speakers, visiblePicture } from './room-events.ts';
import { ASK, Glimpse, Glimpses, PIECE } from './glimpse.ts';
import { get, send, type Way } from './hold.ts';
import { anew, EVERY as SPARE, spare } from './rules.ts';
import { captureScreen, captureSound, hurry, publishScreen, smallScreen, subscriptions, wakeChip } from './screen.ts';
import joined from './assets/join.m4a';
import { address, mine, secretOf } from './link.ts';
import { roomOf, spaces } from './space.ts';
import { rank, read as readSign, type React, SIGN, type Sign, write as writeSign } from './sign.ts';
import type { Scene } from './Picture.svelte';
import { pieces, type Piece } from './math.ts';
import { add, end, type Line, read as readWords, split, sweep } from './words.ts';
import { CHAT, WORDS, readText } from './wire.ts';
import { still } from './still.ts';
import { Files, OFFER, REQUEST, CANCEL, BYTES, NOTE, MAX_FILE, reject, type ChatFile } from './files.ts';
export type { ChatFile } from './files.ts';
export { LONGEST } from './wire.ts';
import E2EEWorker from 'livekit-client/e2ee-worker?worker';

/** As the server counts what a track is of. */
const SCREEN_SHARE = 3;

/** As the weight of their name shows it. Someone who talks quietly is at 0.05 or so. */
const loudness = (p: Participant) => Math.min(1, 0.5 + 4 * p.audioLevel);

/** Too much is lost on the way, or all of it. */
const bad = (quality: ConnectionQuality) => quality === kit.ConnectionQuality.Poor || quality === kit.ConnectionQuality.Lost;

/** Loaded by itself, so that the page is there before it. Everything that needs it waits. */
let kit: typeof import('livekit-client');
const loaded = import('livekit-client').then((it) => (kit = it));

/** Whether the browser gives us the camera and the microphone without asking. Not every browser says. */
const allowed = async () =>
	(await Promise.all((['camera', 'microphone'] as PermissionName[]).map((name) => navigator.permissions?.query({ name }).then((status) => status.state === 'granted', () => false)))).every(Boolean);

export type Person = {
	id: string;
	name: string;
	video?: Track;
	/** It stands still, so that the sound has the line to itself. */
	away?: boolean;
	/** Their camera is off, and not just late. */
	off: boolean;
	muted: boolean;
	talking: boolean;
	/** From 0 to 1. */
	voice: number;
	/** Whose color they have. We are 0. */
	tint: number;
	/** They started the call. */
	host: boolean;
	/** The host made them a co-host. */
	helps: boolean;
	/** Sends something unencrypted, which we don't take. */
	open: boolean;
	/** Their own connection is what makes them hard to see or hear. */
	weak: boolean;
	/** Their screen. */
	screen?: Track;
} & Signed;

/** What someone shows in front of their name. */
type Signed = {
	sign?: 'hand' | React;
	/** Whose turn it is, once more than one hand is up. */
	rank?: number;
};

export type Message = {
	/** Who wrote it. None for our own. */
	id?: string;
	name: string;
	tint: number;
	text: string;
	/** The address, if the message is one and nothing else. */
	link?: string;
	/** Set if there is math in it. */
	pieces?: Piece[];
	/** It didn't get out. */
	lost?: boolean;
	file?: ChatFile;
};

export type Stroke = Mark & {
	id: number;
	/** Who drew it. */
	by: string;
	points: Point[];
	fading: boolean;
};

/** What we see and hear with, by the browser's names, and the id of each. */
type Used = { [kind in MediaDeviceKind]?: string } & { original?: boolean };

/** What we draw with. */
type Pick = {
	/** The eraser leaves no mark, and takes ours away. */
	tool: Tool | 'eraser';
	/** How thick each draws, from 1 to `SIZES`. */
	sizes: Record<Tool, number>;
	/** None until one is picked. */
	color?: number;
};

/** How long a line stays, and then takes to fade. */
const STAYS = 3000;
const FADES = 500;
/** Limits on what someone can make us draw: in all, and what stays of one person's. */
const STROKES = 400;
const KEEPS = 100;
/** How often someone can have us send everything again. */
const AGAIN = 5000;
/** How long something that only tells that it failed is said. The same in the app. */
const FAILED_FOR = 8000;
/** How long the lines on a screen are kept aside after it went, in case it is back. The same in the app. */
const ASIDE = 5000;
/** How the track of a screen is named, with something new for each capture. The same in the app. */
const CAPTURE = 'screen ';
/** How long two screens are up before one gives way, as in the app. A picker that came too late
 * there has its own up for a moment, and nobody stops for that. */
const CROSSED = 1000;

/** More than anyone scrolls back, and a limit on what someone can fill our memory with. */
const KEPT = 500;

/** How long nothing of a camera comes before it has stopped, in ms. It may be held back over there. As in the app. */
const STOPPED = 2000;

/** How long a reaction shows, and how soon after it the same person can show the next. */
const REACTS_FOR = 4000;
const REACTS_EVERY = 1000;
/** Whoever has talked for this long had their turn, and their hand goes down. */
const TURN = 3000;
/** Clear for a voice, and fits a weak line. The same in the app. */
const VOICE = { maxBitrate: 32_000 };
/** What our camera's smallest size may take while the others are held back. With the voice it fits on a line of 100 kbit/s. */
const GENTLE = 30_000;
/** In each packet of a voice, which is 20 ms. */
const SAMPLES = 960;
/** How long it has all it likes before a larger size goes out, in ms. If that is too much already, less gets lost. */
const FULL = 3000;

export type Stage =
	| { at: 'door'; problem?: string }
	| { at: 'joining' }
	/** The host has to let us in. */
	| { at: 'waiting' }
	| { at: 'call'; back: boolean }
	/** `out` if they can't come back. */
	| { at: 'over'; title: string; detail: string; scene: Scene; out?: boolean };

const LOST = {
	audioinput: 'your microphone is gone. plug in another.',
	videoinput: 'your camera is gone. plug in another.'
};

/** Why the site won't let us in, by the status it answers with. */
const REFUSED: Record<number, string> = {
	403: 'you were removed from this call.',
	410: 'the host said not now.',
	409: 'this call is full. try again once someone leaves.',
	423: 'this call is locked. ask whoever started it to unlock it.',
	429: 'too many people at once. try again in a minute.',
	507: 'this server is full right now. try again in a while.'
};

class Refused extends Error {}

/** Whether anything was decoded. A few samples count as heard even with the wrong key. */
function decoded({ type, framesDecoded = 0, totalSamplesReceived = 0, concealedSamples = 0 }: RTCInboundRtpStreamStats) {
	return type === 'inbound-rtp' && (framesDecoded > 0 || (totalSamplesReceived - concealedSamples) * 10 > totalSamplesReceived);
}

function picked(): Pick {
	try {
		const { tool, sizes, thick, color } = JSON.parse(localStorage.getItem('draw') ?? '{}');
		const held = [...TOOLS, 'eraser'];
		// Older ones kept thin or thick, for all of them.
		const size = (tool: Tool) => (sizes?.[tool] >= 1 && sizes[tool] <= SIZES ? Math.round(sizes[tool]) : thick || tool === 'marker' ? THICK : THIN);
		return {
			tool: held.includes(tool) ? tool : 'pen',
			sizes: Object.fromEntries(TOOLS.map((tool) => [tool, size(tool)])) as Pick['sizes'],
			color: COLORS[color] && color
		};
	} catch {
		return { tool: 'pen', sizes: { pen: THIN, marker: THICK, arrow: THIN, box: THIN, text: THIN } };
	}
}

function lastUsed(): Used {
	try {
		return JSON.parse(localStorage.getItem('devices') ?? '{}') ?? {};
	} catch {
		return {};
	}
}

/** A shared screen shows something every second, also when nothing on it moves. After this long, in ms, it is stuck. */
const STILL = 3000;

/** The browser asks the server every 2.5 s whether it is still there. When nothing has come for this long, in ms, not even
 * the answer, the way is gone. The browser itself says so only after twice as long. */
const SILENT = 3000;
/** Something comes all the time if it does this often, in ms. */
const STEADY = 1200;

/** One visit to a call: getting ready, being in it, and how it ended. */
export class Call {
	stage = $state<Stage>({ at: 'door' });
	others = $state.raw<Person[]>([]);
	talking = $state(false);
	voice = $state(0);
	/** Who talked last, 'us' for ourselves. Those with the camera off look at them. */
	talker = $state<string>();
	/** All that is seen of the call is a small window, so no picture is asked for at more than its size. */
	little = false;
	mic = $state.raw<LocalAudioTrack>();
	camera = $state.raw<LocalVideoTrack>();
	micOn = $state(false);
	cameraOn = $state(false);
	/** Unmuted only for as long as space is down. */
	held = $state(false);
	/** The browser is still starting them, or asking. */
	starting = $state(false);
	/** What the browser wouldn't give us. */
	missing = $state<string>();
	/** Because it isn't allowed to, and not because there is none. */
	blocked = $state(false);
	/** What was off when the last call ended. It is off in the next. */
	#off = { mic: false, camera: false };
	/** What there is to pick from. Empty until the browser lets us know. */
	devices = $state.raw<MediaDeviceInfo[]>([]);
	/** Which of them we use. */
	used = $state.raw(lastUsed());
	/** Said while we can't see or hear someone, because of a different key or none. */
	readonly mismatch = $derived.by(() => {
		const open = this.others.filter((person) => person.open);
		if (open.length)
			return `${open.map((person) => person.name).join(', ')} isn't encrypted, so you can't see or hear them.`;
		const locked = this.others.filter((person) => this.#locked.has(person.id));
		if (!locked.length) return;
		if (this.others.length === 1)
			return `you and ${locked[0].name} have different links, so you can't hear each other.`;
		if (locked.length === this.others.length)
			return "this link's key doesn't fit. ask for the link again.";
		return `${locked.map((person) => person.name).join(', ')} joined with a different link.`;
	});
	/** The browser wants a click before it plays sound. */
	silent = $state(false);

	/** As the SDK sees it, before it is here. */
	readonly supported = 'RTCRtpScriptTransform' in window || 'createEncodedStreams' in RTCRtpSender.prototype;
	/** We share our screen. */
	sharing = $state(false);
	shareChanging = $state(false);
	#shareRevoked = false;
	/** Others keep the last picture of it. */
	sharePaused = $state(false);
	/** Whether others hear what we show, if we send its sound at all. */
	shareSound = $state<boolean>();
	/** Only browsers that know of this can send it. */
	readonly canShareSound = 'suppressLocalAudioPlayback' in (navigator.mediaDevices?.getSupportedConstraints() ?? {});
	#still?: MediaStreamTrack;
	#screenSid = $state<string>();
	readonly remoteSharing = $derived(!!this.#screenSid);
	/** Our screen, as we send it. */
	screen = $state.raw<Track>();
	/** What is drawn on shared screens. */
	strokes = $state.raw<Stroke[]>([]);
	pick = $state.raw(picked());
	/** The bar has the drawing tools. */
	tooling = $state(false);
	/** We draw with the pen, but it fades. */
	laser = $state(false);
	/** Who shares theirs. Only one is shown; two people can start at the same moment. */
	readonly sharer = $derived(this.others.find((person) => person.screen));
	readonly canShare = !!navigator.mediaDevices?.getDisplayMedia;
	/** Who may, besides whoever started the call: anyone, nobody else (`hosts`), or one person. */
	show = $state('anyone');
	mayShare = $state(true);
	/** When a share of ours ended without us asking. */
	#unshared = 0;
	/** What people wrote. It is still here when we come back. */
	messages = $state.raw<Message[]>([]);
	/** How many there were, with those we no longer keep. */
	written = $state(0);
	/** Nobody new gets in. */
	shut = $state(false);
	/** People have to be let in. */
	waits = $state(false);
	/** Who waits for that, if we can let them in. */
	waiting = $state.raw<{ id: string; name: string }[]>([]);
	#knocks = 0;
	/** Ends our own waiting. */
	#knocking?: AbortController;
	/** Someone else has been in this call. */
	met = $state(false);
	/** The panel with the link is open. */
	inviting = $state(false);
	/** We closed what says that nobody is here. It comes back once someone has been here since. */
	aloneClosed = $state(false);
	/** Who is in it, before we are. */
	crowd = $state<string>();
	/** And how many, if we may know. */
	inside = $state(0);
	/** Set if we started this call: we can lock it and take people out. */
	readonly #secret: string | undefined;
	/** How many of the others there is room for. */
	places = SHOWN;
	/** The others by id, those with a place first, and when each last talked. */
	#order: string[] = [];
	#heard = new Map<string, number>();
	#tints = new Map<string, number>();
	/** Everyone we met here, by name. */
	#who = new Set<string>();
	readonly hosting: boolean;
	/** The host made us a co-host: we can let people in, share, and end what someone shows. */
	helps = $state(false);
	readonly leads = $derived.by(() => this.hosting || this.helps);
	/** Set while the page says so. */
	promoted = $state(false);
	/** What we asked for and didn't get. */
	failed = $state<string>();
	#failing?: ReturnType<typeof setTimeout>;
	/** Our own connection is what makes it bad. */
	weak = $state(false);
	/** Our picture doesn't go out for now, so that our voice does. */
	heldBack = $state(false);
	#room?: Room;
	#files?: Files;
	#filesEncrypted = $state(false);
	readonly attachmentsReady = $derived(this.stage.at === 'call' && this.stage.back && this.#filesEncrypted);
	/** The last token we were given, to come back as the same person. */
	#last?: string;
	#gone = false;
	#desk?: Desk;
	#pen?: Pen;
	/** Counts our lines, and everyone's. */
	#drawn = 0;
	/** When each sharer last wiped their screen, and whom we told that their line was older. */
	#pages = new Map<string, number>();
	#behind = new Map<string, number>();
	#strokes = 0;
	/** Whose screens were shared when we last looked, and what each capture is called. */
	#shared = new Map<string, string>();
	/** Screens that went, whose lines we keep for a moment. */
	#aside = new Map<string, { name: string; timer?: ReturnType<typeof setTimeout> }>();
	/** When we last sent someone our lines. */
	#answered = new Map<string, number>();
	/** Who gets them once our line is done. */
	#waiting: string[] = [];
	/** Counts goes at the camera and microphone, so a late answer can't turn them on again. */
	#turn = 0;
	#ready = Promise.resolve();
	#locked = new SvelteSet<string>();
	#checking = new WeakSet<Participant>();
	#patience = new WeakMap<Track, Patience>();
	#listening?: ReturnType<typeof setInterval>;
	#waitingForStats = false;
	#sparing?: ReturnType<typeof setInterval>;
	#sparingNow = false;
	/** The pictures we do without for now, how high we have those that aren't whole, and whose we would miss the most. */
	#away = new Set<string>();
	#sizes = new Map<string, number>();
	/** How much of each camera has come, and when that last grew. Those that stopped, maybe as it is held back over there. */
	#came = new Map<string, { frames: number; at: number }>();
	#stopped = new Set<string>();
	#lately = '';
	/** Those of our own that we hold back, when we last heard how they arrive, and how much was lost of a thousand each time. */
	#held = new Set<string>();
	/** What the smallest size of our camera may take otherwise. */
	#least?: number;
	/** When it last was gentle. */
	#gentle = -FULL;
	#reports = new Map<string, number>();
	#sent = { lost: 0, all: 0 };
	/** Someone's Mac records the call, or wants to. */
	rec = $state.raw<Rec>();
	/** When that last changed. */
	recSince = 0;
	/** Which one we said no to, or took back our yes for. */
	#no = $state<number>();
	#consent?: Consent;
	/** What people say, as text. */
	said = $state.raw<Line[]>([]);
	/** Someone's words came, so there is room for them from now on. */
	captioned = $state(false);
	#sweeping?: ReturnType<typeof setTimeout>;
	#crossed?: ReturnType<typeof setTimeout>;
	/** When our hand went up. */
	hand = $state<number>();
	/** What we show in front of our own name. */
	signed = $state.raw<Signed>({});
	/** Who raised a hand last. */
	raised = $state('');
	/** The others' hands and everyone's reactions, and since when. */
	#hands = new Map<string, number>();
	#reacts = new Map<string, { react: React; at: number }>();
	/** When we last told someone that our hand is up. */
	#told = new Map<string, number>();
	/** When we last asked for hands or lines, and the next time, if that has to wait. */
	#asked = 0;
	#asking?: ReturnType<typeof setTimeout>;
	/** How long we have talked with our hand up, and since when we do. */
	#talked = 0;
	#floor?: { since: number; timer: ReturnType<typeof setTimeout> };
	#speakers = new Speakers(document.createElement('div'));

	constructor(
		readonly id: string,
		readonly key: string
	) {
		this.#secret = secretOf(id);
		this.hosting = !!this.#secret;
		this.waits = waits(id, readDoor());
		this.#last = sessionStorage.getItem(this.#seat) ?? undefined;
		// A copy of this tab gets a copy of this too, and would push us out of the call.
		sessionStorage.removeItem(this.#seat);
		for (const name of ['camera', 'microphone'] as PermissionName[])
			navigator.permissions
				?.query({ name })
				.then((status) => (status.onchange = () => status.state === 'granted' && !this.#gone && this.retry()))
				// Not every browser knows these.
				.catch(console.warn);
	}

	get #seat() {
		return `seat ${this.id}`;
	}

	/** The page is going away, maybe only to load again: a locked call then knows us by this. */
	park() {
		if (this.#last) sessionStorage.setItem(this.#seat, this.#last);
	}

	/** Lets nobody new in, or lets them in again. */
	lock(locked: boolean) {
		return this.#ask({ locked }, locked ? "couldn't lock the call" : "couldn't unlock the call");
	}

	/** Takes someone out, and locks the call so they can't walk back in. */
	remove(person: Person) {
		return this.#ask({ remove: person.id }, `couldn't remove ${person.name}`);
	}

	/** Ends what someone shows. They can start again if they may. */
	stopShare(person: Person) {
		return this.#ask({ stop: person.id }, `couldn't stop ${person.name}'s sharing`);
	}

	/** Makes someone a co-host until they leave, or takes that back. */
	cohost({ id, name, helps }: Person) {
		return this.#ask({ cohost: id, on: !helps }, helps ? `couldn't take that back from ${name}` : `couldn't make ${name} a co-host`);
	}

	/** Says who may show their screen, see `show`. */
	letShare(who: string) {
		return this.#ask({ show: who }, "couldn't change who can share");
	}

	/** Makes people wait until we let them in, or not. */
	hold(waits: boolean) {
		return this.#ask({ waits }, "couldn't change who has to wait");
	}

	/** Lets in someone who waits, or `all` of them. */
	async admit(id: string) {
		await this.#ask({ admit: id }, "couldn't let them in");
		await this.#queue();
	}

	async deny(id: string) {
		await this.#ask({ deny: id }, "couldn't say no");
		await this.#queue();
	}

	async #queue() {
		const room = this.#room;
		const response = await this.#host({ queue: true }).catch(console.error);
		if (response?.ok) this.waiting = await response.json();
		// Nothing else asks until someone new comes.
		else setTimeout(() => this.#room === room && this.leads && this.waits && this.#queue(), 2000);
	}

	#host(what: object) {
		return fetch('/api/host', {
			method: 'POST',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({ host: this.#secret, again: this.#secret ? undefined : this.#last, room: this.id, ...what }),
			keepalive: true
		});
	}

	async #ask(what: object, failed: string) {
		this.failed = undefined;
		try {
			const response = await this.#host(what);
			if (response.status === 409) {
				this.#fail("there isn't room for them.");
				return;
			}
			if (!response.ok) throw new Error(`host: ${response.status}`);
		} catch (e) {
			console.error(e);
			this.#fail(`${failed}. try again.`);
		}
	}

	/** Says what went wrong, long enough to be read. What still holds is put in `failed` instead, and stays. */
	#fail(what: string) {
		this.failed = what;
		clearTimeout(this.#failing);
		this.#failing = setTimeout(() => this.failed === what && (this.failed = undefined), FAILED_FOR);
	}

	/** Turns on the camera and microphone, only shown to us until we join. */
	prepare() {
		this.look();
		return (this.#ready = this.#prepare());
	}

	/** Sees how many are in the call. */
	async look() {
		if (this.stage.at !== 'door') return;
		try {
			const response = await fetch(`/api/room/${this.id}`);
			const found = response.ok ? await response.json() : undefined;
			const out = found?.locked && !this.hosting && !this.#last;
			if (found) this.waits = !!found.waits;
			// Whoever waits doesn't get to know who is there.
			this.crowd = found && !out && !this.waits ? crowd(found) : '';
			this.inside = this.crowd ? found!.here : 0;
			// What kept us out may be over.
			const over = [found?.locked === false && REFUSED[423], found?.full === false && REFUSED[409]];
			if (this.stage.at === 'door' && this.stage.problem && over.includes(this.stage.problem)) this.stage = { at: 'door' };
			// Said before they try, too.
			if (out && this.stage.at === 'door' && !this.stage.problem) this.stage = { at: 'door', problem: REFUSED[423] };
		} catch (e) {
			console.error(e);
			this.crowd = '';
			this.inside = 0;
		}
	}

	/** `off` is what starts muted. */
	async #prepare(off = { mic: false, camera: false }) {
		const turn = ++this.#turn;
		this.starting = true;
		await loaded;
		// Or whatever else there is, if that one is gone.
		const audio = !this.mic && this.#sound(this.used.audioinput);
		const video = !this.camera && { deviceId: this.used.videoinput, resolution: kit.VideoPresets.h720.resolution };
		this.blocked = false;
		/** Each as it comes, into the call too if we are in it by now. */
		const take = async (tracks: LocalTrack[]) => {
			for (const track of tracks) if (off[track.kind === kit.Track.Kind.Audio ? 'mic' : 'camera']) await track.mute();
			if (turn !== this.#turn) return tracks.forEach((track) => track.stop());
			for (const track of tracks) {
				// Another one was picked while this one started.
				if (track.kind === kit.Track.Kind.Audio ? this.mic : this.camera) {
					track.stop();
					continue;
				}
				this.#own(track);
				void this.#publish(track);
			}
		};
		const apart = async () => {
			const each = await Promise.allSettled([
				audio ? kit.createLocalTracks({ audio, video: false }).then(take) : undefined,
				video ? kit.createLocalTracks({ audio: false, video }).then(take) : undefined
			]);
			this.blocked = each.some((got) => got.status === 'rejected' && got.reason?.name === 'NotAllowedError');
		};
		// Together, so the browser asks once. One of them missing must not cost us the other. Where it won't ask,
		// apart from the start: a camera can take seconds to give its first picture, and the microphone shouldn't wait for it.
		if (audio && video && (await allowed())) await apart();
		else await kit.createLocalTracks({ audio, video }).then(take, apart);
		if (turn !== this.#turn) return;
		this.starting = false;
		this.#lookForMissing();
		// Not every browser can, and none needs it to share.
		if (this.canShare) wakeChip().catch(() => {});
		await this.findDevices();
	}

	#lookForMissing() {
		const gone = [!this.camera && 'camera', !this.mic && 'mic'].filter(Boolean);
		this.missing = !gone.length
			? undefined
			: this.blocked
				? `${gone.join(' and ')} blocked. allow ${gone.length > 1 ? 'them' : 'it'} beside the address.`
				: `no ${gone.join(' or ')} found. you can join without.`;
	}

	/** Asks once more for what the browser wouldn't give us. */
	async retry() {
		if (this.starting || !this.missing || this.stage.at === 'over') return;
		const { mic, camera } = this;
		this.failed = undefined;
		await (this.#ready = this.#prepare());
		if (this.stage.at !== 'call') return;
		if (!mic) await this.#publish(this.mic);
		if (!camera) await this.#publish(this.camera);
		this.failed = this.missing;
	}

	async findDevices() {
		await loaded;
		const found = (await navigator.mediaDevices?.enumerateDevices().catch(console.error)) ?? [];
		// Without permission they have no id.
		this.devices = found.filter(({ deviceId, kind }) => deviceId && (kind !== 'audiooutput' || kit.supportsAudioOutputSelection()));
		for (const [kind, track] of this.#unplugged) {
			// Not while the SDK still tries itself.
			if (!track.isMuted || !this.devices.some((device) => device.kind === kind)) continue;
			await this.#unmute(track);
			this.#lookAtUs();
		}
	}

	/** What was on when it was unplugged. It goes on as soon as there is another one. */
	#unplugged = new Map<'audioinput' | 'videoinput', LocalTrack>();

	#use(kind: MediaDeviceKind, id?: string) {
		this.used = { ...this.used, [kind]: id };
	}

	/** What we ask of the microphone. Music isn't cleaned up. */
	#sound(deviceId?: AudioCaptureOptions['deviceId']) {
		const clean = !this.used.original;
		return { deviceId, echoCancellation: clean, noiseSuppression: clean, autoGainControl: clean, voiceIsolation: clean };
	}

	/** Sends the microphone as it is, for the next call too, or cleaned up for talking. */
	async soundAs(original: boolean) {
		this.used = { ...this.used, original };
		localStorage.setItem('devices', JSON.stringify(this.used));
		const { mic } = this;
		if (!mic) return;
		try {
			await mic.restartTrack(this.#sound(this.used.audioinput && { exact: this.used.audioinput }));
			// How it is sent is settled when it is published.
			if (!this.#room?.localParticipant.getTrackPublication(kit.Track.Source.Microphone)) return;
			await this.#room.localParticipant.unpublishTrack(mic, false);
			await this.#publish(mic);
		} catch (e) {
			console.error(e);
			this.#drop(mic);
		}
		this.#lookAtUs();
	}

	/** Changes to another camera, microphone or speaker, for the next call too. */
	async change({ kind, deviceId: id }: MediaDeviceInfo) {
		this.failed = undefined;
		const before = this.used[kind];
		const turn = this.#turn;
		this.#use(kind, id);
		try {
			if (kind === 'audiooutput') await this.#room?.switchActiveDevice(kind, id);
			else {
				const track = kind === 'audioinput' ? this.mic : this.camera;
				if (track) {
					// Only asked for, the browser takes it as a hint and gives us the first.
					await track.setDeviceId({ exact: id });
				} else {
					const video = { deviceId: id, resolution: kit.VideoPresets.h720.resolution };
					const [made] = await kit.createLocalTracks(kind === 'audioinput' ? { audio: this.#sound(id) } : { video });
					if (turn !== this.#turn) return made.stop();
					// The one we were starting with came first.
					const came = kind === 'audioinput' ? this.mic : this.camera;
					if (came) {
						made.stop();
						await came.setDeviceId({ exact: id });
					} else {
						this.#own(made);
						this.#lookForMissing();
						await this.#publish(made);
					}
				}
			}
			localStorage.setItem('devices', JSON.stringify(this.used));
		} catch (e) {
			console.error(e);
			if (turn !== this.#turn) return;
			this.#fail(`couldn't use that ${{ audioinput: 'microphone', videoinput: 'camera', audiooutput: 'speaker' }[kind]}.`);
			this.#use(kind, before);
			// It was let go to try the other.
			const track = kind === 'audioinput' ? this.mic : kind === 'videoinput' ? this.camera : undefined;
			if (track) await track.setDeviceId(before ? { exact: before } : 'default').catch(() => this.#drop(track));
		}
		this.#lookAtUs();
	}

	#own(track: LocalTrack) {
		if (track.kind === kit.Track.Kind.Audio) this.mic = track as LocalAudioTrack;
		else this.camera = track as LocalVideoTrack;
		const kind = track.kind === kit.Track.Kind.Audio ? 'audioinput' : 'videoinput';
		const see = () => this.#use(kind, track.mediaStreamTrack.getSettings().deviceId);
		see();
		// With another one, if ours was unplugged.
		track.on(kit.TrackEvent.Restarted, see);
		// Unplugged. Once it is published the SDK asks for the same one again, or for another microphone, and mutes if that fails.
		track.on(kit.TrackEvent.Ended, () => {
			if (!this.#room?.localParticipant.trackPublications.size) this.#drop(track);
			else if (!track.isMuted) this.#unplugged.set(kind, track);
		});
		track.on(kit.TrackEvent.Restarted, () => {
			this.#unplugged.delete(kind);
			if (this.failed === LOST[kind]) this.failed = undefined;
		});
		track.on(kit.TrackEvent.Muted, () => {
			if (this.#unplugged.get(kind) !== track) return;
			this.failed = LOST[kind];
			this.#lookAtUs();
			this.findDevices().catch(console.error);
		});
		this.#lookAtUs();
	}

	#drop(track: LocalTrack) {
		track.stop();
		for (const [kind, gone] of this.#unplugged) if (gone === track) this.#unplugged.delete(kind);
		if (this.mic === track) this.mic = undefined;
		if (this.camera === track) this.camera = undefined;
		// Or others go on looking at this one, and not at the next.
		this.#room?.localParticipant.unpublishTrack(track).catch(console.error);
		this.#lookForMissing();
		this.#lookAtUs();
	}

	/** The browser can mute a track by itself, so ask the tracks. */
	#lookAtUs() {
		this.micOn = !!this.mic && !this.mic.isMuted;
		this.cameraOn = !!this.camera && !this.camera.isMuted;
	}

	/** With another one, if ours went away while it was off. */
	async #unmute(track?: LocalTrack) {
		try {
			await track?.unmute();
		} catch (e) {
			console.error(e);
			await track!.setDeviceId('default');
			await track!.unmute().catch(() => this.#drop(track!));
		}
	}

	async toggleMic() {
		this.held = false;
		await (this.micOn ? this.mic?.mute() : this.#unmute(this.mic));
		this.#lookAtUs();
	}

	/** Push to talk: unmuted for as long as it is held. */
	async talk(on: boolean) {
		if (on ? this.micOn || !this.mic : !this.held) return;
		this.held = on;
		await (on ? this.#unmute(this.mic) : this.mic?.mute());
		this.#lookAtUs();
	}

	async toggleCamera() {
		await (this.cameraOn ? this.camera?.mute() : this.#unmute(this.camera));
		this.#lookAtUs();
	}

	async toggleShare(sound = false) {
		const room = this.#room;
		if (!room || this.shareChanging || (!this.sharing && (this.#screenSid || !this.mayShare))) return;
		this.shareChanging = true;
		try {
			const participant = room.localParticipant;
			if (this.sharing) await participant.setScreenShareEnabled(false);
			else {
				const tracks = await participant.createScreenTracks({ ...captureScreen, audio: sound && captureSound });
				// A restored grant is for a new user action, not this old picker. Nor is there room once someone else shares.
				if (this.#room !== room || this.#gone || this.#shareRevoked || !this.mayShare || this.#screenSid) {
					tracks.forEach(track => track.stop());
					return;
				}
				await hurry(room);
				const name = CAPTURE + crypto.randomUUID().slice(0, 8);
				const results = await Promise.allSettled(tracks.map(track => participant.publishTrack(track, {
					...publishScreen, name: track.kind === kit.Track.Kind.Video ? name : undefined, screenShareSimulcastLayers: [new kit.VideoPreset(...smallScreen(track.mediaStreamTrack.getSettings()))]
				})));
				const failed = results.find(result => result.status === 'rejected');
				if (failed) {
					await Promise.allSettled(tracks.map(track => participant.unpublishTrack(track)));
					tracks.forEach(track => track.stop());
					throw failed.reason;
				}
				// Nothing drawn on what was shared before is in its place on this.
				this.#wipe();
			}
		} catch (e) {
			// Closing the picker without choosing lands here too.
			console.error(e);
		} finally {
			await this.#finishShare(room);
		}
	}

	/** A grant restored while the picker is open must not resurrect the revoked share. */
	#revokeShare(room: Room) {
		this.#shareRevoked = true;
		if (this.shareChanging) return;
		this.shareChanging = true;
		void this.#finishShare(room);
	}

	async #finishShare(room: Room) {
		try {
			while (this.#room === room && this.#shareRevoked) {
				this.#shareRevoked = false;
				this.#goOn();
				await room.localParticipant.setScreenShareEnabled(false);
				const audio = room.localParticipant.getTrackPublication(kit.Track.Source.ScreenShareAudio)?.track;
				if (audio) await room.localParticipant.unpublishTrack(audio);
			}
		} catch (e) {
			console.error(e);
		} finally {
			if (this.#room === room) {
				this.#shareRevoked = false;
				this.shareChanging = false;
				this.#look(room);
			}
		}
	}

	/** Leaves others with the last picture of our screen, until it goes on. */
	async pauseShare() {
		const room = this.#room;
		const track = room?.localParticipant.getTrackPublication(kit.Track.Source.ScreenShare)?.track;
		const sender = track?.sender;
		if (!room || !track || !sender || this.shareChanging) return;
		const current = () => this.#room === room && track.sender === sender && room.localParticipant.getTrackPublication(kit.Track.Source.ScreenShare)?.track === track;
		this.shareChanging = true;
		let picture: MediaStreamTrack | undefined;
		try {
			// Not pauseUpstream, which takes the screen away from everyone.
			picture = this.sharePaused ? undefined : await still(track.mediaStreamTrack);
			if (!current()) return;
			await sender.replaceTrack(picture ?? track.mediaStreamTrack);
			if (!current()) return;
			this.#goOn();
			this.#still = picture;
			this.sharePaused = !!picture;
			picture = undefined; // #goOn now owns it.
			await this.#hush();
		} catch (e) {
			console.error(e);
		} finally {
			picture?.stop();
			await this.#finishShare(room);
		}
	}

	muteShare() {
		this.shareSound = !this.shareSound;
		return this.#hush();
	}

	/** What we show is heard if we want that, and not while it is paused. */
	async #hush() {
		const sound = this.#room?.localParticipant.getTrackPublication(kit.Track.Source.ScreenShareAudio);
		await (this.shareSound && !this.sharePaused ? sound?.unmute() : sound?.mute());
	}

	/** Our own line is gone for a moment. */
	get #adrift() {
		return this.stage.at === 'call' && !this.stage.back;
	}

	/** Who went only because our line did. */
	#dropped = new Set<string>();

	#goOn() {
		this.#still?.stop();
		this.#still = undefined;
		this.sharePaused = false;
	}

	/** What there is of a shared screen while our line can't carry it as video. */
	#glimpse = $state.raw<{ id: string; url: string }>();
	#glimpses = new Glimpses();
	/** Which screen we get that way, and how much of its video had come before. */
	#glimpsed?: { id: string; frames: number };
	/** How much has come from the server, and since when no more. */
	#reached = { much: 0, at: 0, steady: 0 };
	/** How much of the video of a screen has come, and since when no more. */
	#moved = { id: '', frames: 0, at: 0 };

	/** Until the video is back on show. Their line can be the weak one, and then it just stops. */
	#peek(room: Room, away: Set<string>, frames: (id: string) => number) {
		const id = this.#screenSid, now = performance.now();
		if (id && (this.#moved.id !== id || this.#moved.frames !== frames(id))) this.#moved = { id, frames: frames(id), at: now };
		if (this.#glimpsed && (this.#glimpsed.id !== id || (!away.has(id) && frames(id) > this.#glimpsed.frames))) this.#unpeek();
		if (!id || this.#glimpsed || (!away.has(id) && now - this.#moved.at < STILL)) return;
		const peer = [...room.remoteParticipants.values()].find((person) => person.trackPublications.has(id))?.identity;
		if (!peer) return;
		const ours = this.#glimpsed = { id, frames: frames(id) };
		this.#glimpses.watch(room, peer, id, () => this.#room === room && this.#glimpsed === ours, (picture) => {
			if (this.#glimpsed !== ours) return;
			if (this.#glimpse) URL.revokeObjectURL(this.#glimpse.url);
			this.#glimpse = { id, url: URL.createObjectURL(picture) };
		}).catch(console.error);
	}

	#unpeek() {
		if (this.#glimpse) URL.revokeObjectURL(this.#glimpse.url);
		this.#glimpse = this.#glimpsed = undefined;
	}

	/** The screen on show, and whose it is. */
	readonly shown = $derived(
		this.sharer
			? { id: this.sharer.id, track: this.sharer.screen!, glimpse: this.#glimpse?.id === this.#screenSid ? this.#glimpse?.url : undefined }
			: this.screen && { id: this.#room!.localParticipant.identity, track: this.screen }
	);

	/** The color picked, or else by place among everyone here, so that no two people have the same. */
	readonly color = $derived(
		this.pick.color ??
			this.others.filter((person) => person.id < this.#room!.localParticipant.identity).length % COLORS.length
	);

	/** Lines of ours that stay, on the screen on show. */
	readonly ours = $derived(
		this.strokes.filter(({ on, by, look }) => look.keep && on === this.shown?.id && by === this.#desk?.us.identity)
	);

	/** What the next mark looks like. The laser is a pen that fades. */
	readonly ink = $derived.by((): Look => {
		const tool = this.laser || this.pick.tool === 'eraser' ? 'pen' : this.pick.tool;
		return { tool, size: this.pick.sizes[tool], color: this.color, keep: !this.laser };
	});

	/** What undo takes back, the last first: a mark of ours by its number, or what was erased at once. */
	done = $state.raw<(number | Stroke[])[]>([]);
	/** What the eraser took since it went down. */
	#erased: Stroke[] = [];

	/** Picks what to draw with, for the next call too. */
	choose(change: Partial<Pick>) {
		this.pick = { ...this.pick, ...change };
		localStorage.setItem('draw', JSON.stringify(this.pick));
	}

	use(tool: Pick['tool']) {
		this.laser = false;
		this.choose({ tool });
	}

	/** Puts the tools away. The next line is one that stays. */
	putDown() {
		this.tooling = this.laser = false;
	}

	/** A size thicker or thinner for what is held, as far as there are sizes. */
	resize(by: number) {
		const { tool } = this.ink;
		const size = Math.min(Math.max(this.pick.sizes[tool] + by, 1), SIZES);
		if (size !== this.pick.sizes[tool]) this.choose({ sizes: { ...this.pick.sizes, [tool]: size } });
	}

	/** Draws on the screen on show, to there. */
	draw(point: Point) {
		if (!this.#pen && this.shown && this.#desk) {
			const mark = { on: this.shown.id, line: this.#drawn++, look: this.ink, page: this.#pages.get(this.shown.id) ?? 0 };
			this.#pen = this.#desk.start(mark, this.#stroke(this.#desk.us.identity, mark));
			if (mark.look.keep) this.done = [...this.done, mark.line];
		}
		this.#pen?.add(point);
	}

	/** Ends the line, or what the eraser did. */
	lift() {
		this.#pen?.lift();
		this.#pen = undefined;
		if (this.#erased.length) this.done = [...this.done, this.#erased.splice(0)];
		for (const id of this.#waiting.splice(0)) this.#again(id);
	}

	/** Puts words on the screen on show. */
	write(point: Point, text: string) {
		if (!this.shown || !this.#desk || !text) return;
		const mark = { on: this.shown.id, line: this.#drawn++, look: this.ink, text, page: this.#pages.get(this.shown.id) ?? 0 };
		this.#stroke(this.#desk.us.identity, mark)([point]);
		this.#desk.again(mark, [point]);
		this.done = [...this.done, mark.line];
	}

	/** Takes marks of ours away, until lifted. */
	erase(marks: Stroke[]) {
		for (const mark of marks) {
			this.#erased.push(mark);
			this.#cut(mark.by, mark.on, mark.line, true);
		}
	}

	/** Takes back the last thing we did that is still there to take back. */
	undo() {
		const us = this.#desk?.us.identity;
		const done = [...this.done];
		while (us && this.shown && done.length) {
			const last = done.pop()!;
			if (typeof last === 'number') {
				if (!this.ours.some(({ line }) => line === last)) continue;
				this.#cut(us, this.shown.id, last, true);
			} else {
				const back = last.filter(({ on }) => on === this.shown?.id);
				if (!back.length) continue;
				for (const { on, line, look, text, page, points } of back) {
					this.#stroke(us, { on, line, look, text, page })(points);
					this.#desk!.again({ on, line, look, text, page }, points);
				}
			}
			break;
		}
		this.done = done;
	}

	/** Ours, or everything if it is our screen. */
	clear() {
		const us = this.#desk?.us.identity;
		if (!us || !this.shown) return;
		if (this.shown.id === us) return this.#wipe();
		if (this.ours.length) this.done = [...this.done, this.ours];
		this.#cut(us, this.shown.id, 'mine', true);
	}

	/** Takes everything from our screen. Whoever is cut off hears of it by the page, once back. */
	#wipe() {
		const us = this.#desk!.us.identity;
		const page = Math.max(Date.now(), (this.#pages.get(us) ?? 0) + 1);
		this.#pages.set(us, page);
		this.#cut(us, us, 'all', true);
		this.#desk!.page(us, page);
	}

	#cut(by: string, on: string, cut: Cut, tell = false) {
		this.strokes = this.strokes.filter(
			(stroke) => stroke.on !== on || (cut !== 'all' && (stroke.by !== by || (cut !== 'mine' && stroke.line !== cut)))
		);
		if (tell) this.#desk?.cut(on, cut);
	}

	/** Sends our lines that stay to someone new, or to all. Those kept aside only to whose screen it is: they ask before we see it. */
	#again(to?: string) {
		for (const { by, look, on, line, text, page, points } of this.strokes)
			if (look.keep && by === this.#desk?.us.identity && (!this.#aside.has(on) || on === to)) this.#desk.again({ on, line, look, text, page }, points, to);
	}

	#hear(by: string, said: Said) {
		if ('cut' in said) return this.#cut(by, said.on, said.cut);
		if ('line' in said) {
			const page = this.#pages.get(said.on) ?? 0;
			if ((said.page ?? page) >= page) return this.#stroke(by, said);
			// From before we wiped our screen, so they missed that.
			if (said.on === this.us && this.#behind.get(by) !== page) {
				this.#behind.set(by, page);
				this.#desk?.page(said.on, page, by);
			}
			return;
		}
		if ('page' in said) {
			if (said.page <= (this.#pages.get(said.on) ?? 0)) return;
			this.#pages.set(said.on, said.page);
			this.strokes = this.strokes.filter((stroke) => stroke.on !== said.on || (stroke.page ?? said.page) >= said.page);
			return;
		}
		if (Date.now() - (this.#answered.get(by) ?? 0) < AGAIN) return;
		this.#answered.set(by, Date.now());
		const page = this.#pages.get(this.us);
		if (page) this.#desk?.page(this.us, page, by);
		// The line being drawn would be cut short.
		if (this.#pen) this.#waiting.push(by);
		else this.#again(by);
	}

	/** Forgets what was drawn on a screen no longer shared, or by someone who left. */
	#tidy(room: Room) {
		// Everyone seems gone while our line starts over. Who really is shows once we are back.
		if (this.#adrift) return;
		const sharing = new Map(
			[room.localParticipant, ...room.remoteParticipants.values()].flatMap((person) => {
				const screen = person.getTrackPublication(kit.Track.Source.ScreenShare);
				return screen ? [[person.identity, screen.trackName] as const] : [];
			})
		);
		const ended: string[] = [];
		let went = false, back = false;
		// Whether they left shows only after their screen is gone, so that is not asked.
		for (const [id, name] of this.#shared) {
			if (sharing.get(id) === name) continue;
			went = true;
			if (!sharing.has(id) && name.startsWith(CAPTURE)) this.#setAside(id, name);
			else ended.push(id);
		}
		for (const [id, { name, timer }] of this.#aside) {
			if (!sharing.has(id)) continue;
			clearTimeout(timer);
			this.#aside.delete(id);
			if (sharing.get(id) === name) back = true;
			else ended.push(id);
		}
		const stays = ({ on, by }: Stroke) =>
			!ended.includes(on) && (by === room.localParticipant.identity || room.remoteParticipants.has(by) || (by === on && this.#aside.has(on)));
		if (!this.strokes.every(stays)) this.strokes = this.strokes.filter(stays);
		if (went) this.putDown();
		// Of the lines on it, only those to come would reach us.
		if ([...sharing].some(([id, name]) => id !== room.localParticipant.identity && this.#shared.get(id) !== name)) {
			this.#asked = Date.now();
			this.#desk?.ask();
		}
		this.#shared = sharing;
		// Whoever lost ours meanwhile gets them now.
		if (back) this.#again();
	}

	/** Its lines are on no picture until it is back, and are forgotten if that takes long. */
	#setAside(id: string, name: string) {
		clearTimeout(this.#aside.get(id)?.timer);
		const timer = setTimeout(() => {
			this.#aside.delete(id);
			this.strokes = this.strokes.filter((stroke) => stroke.on !== id);
		}, ASIDE);
		this.#aside.set(id, { name, timer });
	}

	/** A new line, to add points to. Unless it stays, it goes once nothing has been added for a while. */
	#stroke(by: string, { on, line, look, text, page }: Mark) {
		const id = this.#strokes++;
		const change = (change: Partial<Stroke>) =>
			(this.strokes = this.strokes.map((stroke) => (stroke.id === id ? { ...stroke, ...change } : stroke)));
		// It may be sent once more.
		const before = this.strokes.filter((stroke) => stroke.by !== by || stroke.line !== line);
		const drop = (stroke: Stroke) => before.splice(before.indexOf(stroke), 1);
		const theirs = before.filter((stroke) => stroke.look.keep && stroke.by === by);
		if (look.keep && theirs.length >= KEEPS) drop(theirs[0]);
		if (before.length >= STROKES) drop(before.find((stroke) => !stroke.look.keep) ?? before[0]);
		this.strokes = [...before, { id, by, on, line, look, text, page, points: [], fading: false }];
		let points: Point[] = [];
		let timer: ReturnType<typeof setTimeout>;
		const rest = () => {
			if (look.keep) return;
			clearTimeout(timer);
			timer = setTimeout(() => {
				change({ fading: true });
				timer = setTimeout(() => (this.strokes = this.strokes.filter((stroke) => stroke.id !== id)), FADES);
			}, STAYS);
		};
		rest();
		const grow = (more: Point[]) => {
			points = [...points, ...more];
			if (isShape(look.tool) && points.length > 2) points = [points[0], points.at(-1)!];
			change({ points, fading: false });
			rest();
		};
		// Ours is at the mouse at once.
		if (by === this.#desk?.us.identity) return grow;
		const late: Point[] = [];
		const glide = () => {
			grow(late.splice(0, step(late.length)));
			if (late.length) requestAnimationFrame(glide);
		};
		return (more: Point[]) => {
			if (!late.length) requestAnimationFrame(glide);
			late.push(...more);
		};
	}

	async offer(file: File) {
		const files = this.#files;
		const offered = await files?.offer(file) ?? false;
		if (this.#files !== files || this.#gone) return false;
		if (!offered) this.#fail("couldn't share that file. each can be up to 10 MB, and all of yours in a call 20 MB.");
		return offered;
	}

	async download(message: Message) {
		if (!message.file || !message.id) return;
		const files = this.#files;
		const downloaded = await files?.download(message.id, message.file.id);
		if (this.#files !== files || this.#gone) return;
		if (!downloaded) this.#fail("couldn't get that file. try again in a moment.");
	}

	cancel(message: Message) {
		if (message.id && message.file) this.#files?.cancel(message.id, message.file.id);
	}

	async say(text: string) {
		try {
			await this.#room!.localParticipant.sendText(text, { topic: CHAT });
			this.#add({ name: 'you', tint: 0, text });
		} catch (e) {
			console.error(e);
			this.#add({ name: 'you', tint: 0, text, lost: true });
		}
	}

	toggleHand() {
		if (this.hand) this.#lower();
		else {
			this.hand = Date.now();
			this.#sign({ up: this.hand });
			this.#look(this.#room!);
		}
	}

	#lower() {
		this.hand = undefined;
		this.#talked = 0;
		this.#sign('down');
		this.#look(this.#room!);
	}

	react(react: React) {
		if (this.#show(this.#room!, this.#room!.localParticipant.identity, react)) this.#sign(react);
	}

	/** Who we are to the others. */
	get us() {
		return this.#room?.localParticipant.identity ?? '';
	}

	/** Whether we still have to say if we may be recorded. */
	get asked() {
		return !!this.rec && this.rec.n !== this.#no && !this.rec.yes.includes(this.us);
	}

	/** Says whether we may be recorded, also after having said the other. */
	agree(yes: boolean) {
		this.#no = yes ? undefined : this.rec?.n;
		this.#answer(this.#consent?.answer(yes));
	}

	/** Tells the others, if there is something to, and takes over what changed. */
	#answer(word?: ReturnType<Consent['hear']>) {
		const [before, rec] = [this.rec, this.#consent?.rec];
		if (before?.n !== rec?.n || before?.at !== rec?.at || before?.ms !== rec?.ms) this.recSince = Date.now();
		this.rec = rec;
		if (word) this.#room!.localParticipant.sendText(writeRec(word), { topic: REC }).catch(console.error);
	}

	#sign(sign: Sign, to?: string) {
		const only = to ? { destinationIdentities: [to] } : {};
		this.#room!.localParticipant.sendText(writeSign(sign), { topic: SIGN, ...only }).catch(console.error);
	}

	/** Shows a reaction, unless they had one just now. */
	#show(room: Room, id: string, react: React) {
		if (Date.now() - (this.#reacts.get(id)?.at ?? 0) < REACTS_EVERY) return false;
		this.#reacts.set(id, { react, at: Date.now() });
		this.#look(room);
		setTimeout(() => room === this.#room && this.stage.at === 'call' && this.#look(room), REACTS_FOR);
		return true;
	}

	/** Forgets the others' hands and lines and has them send again, once they would answer. Until then both stay. */
	#askAgain(room: Room) {
		clearTimeout(this.#asking);
		this.#asking = setTimeout(() => {
			if (this.#room !== room || this.#adrift) return;
			// Asked for a new screen meanwhile.
			if (Date.now() < this.#asked + AGAIN) return this.#askAgain(room);
			this.#hands.clear();
			this.strokes = this.strokes.filter((stroke) => stroke.by === room.localParticipant.identity);
			this.#asked = Date.now();
			this.#sign('ask');
			this.#desk?.ask();
		}, this.#asked + AGAIN + 500 - Date.now());
	}

	/**
	 * What was sent to us while the line was away is lost, and every picture after builds on it. A browser asks for a
	 * whole one only after seconds without any. So the server is told to pause and take up again each one we watch,
	 * which makes it ask whoever sends it. The pause has to outlast the 100 ms it waits before it acts on that.
	 */
	#whole(room: Room) {
		const watched = [...room.remoteParticipants.values()].flatMap((person) => [...person.videoTrackPublications.values()]).filter((track) => track.isSubscribed && track.isEnabled);
		for (const track of watched) track.setEnabled(false);
		setTimeout(() => {
			// Not what sound does without since.
			for (const track of watched) if (!this.#away.has(track.trackSid)) track.setEnabled(true);
		}, 150);
	}

	#see(room: Room, id: string, sign: Sign) {
		if (sign === 'ask') {
			if (!this.hand || Date.now() - (this.#told.get(id) ?? 0) < AGAIN) return;
			this.#told.set(id, Date.now());
			this.#sign({ up: this.hand }, id);
		} else if (typeof sign === 'object') {
			if (!this.#hands.has(id)) this.raised = `${room.remoteParticipants.get(id)!.name || 'someone'} raised a hand`;
			// A clock that is ahead pushes nobody back.
			this.#hands.set(id, Math.min(sign.up, Date.now()));
			this.#look(room);
		} else if (sign === 'down') {
			this.#hands.delete(id);
			this.raised = '';
			this.#look(room);
		} else this.#show(room, id, sign);
	}

	/** Our hand goes down once we had our turn. */
	#watchTurn() {
		const on = this.talking && !!this.hand;
		if (on === !!this.#floor) return;
		if (on) this.#floor = { since: Date.now(), timer: setTimeout(() => this.#lower(), TURN - this.#talked) };
		else {
			clearTimeout(this.#floor!.timer);
			if (this.hand) this.#talked += Date.now() - this.#floor!.since;
			this.#floor = undefined;
		}
	}

	#sweep() {
		clearTimeout(this.#sweeping);
		this.said = sweep(this.said, Date.now());
		if (this.said.length)
			this.#sweeping = setTimeout(() => this.#sweep(), Math.min(...this.said.map(({ id }) => end(this.said, id))) - Date.now());
	}

	#add(message: Message) {
		this.written++;
		const link = address(message.text);
		const parts = link ? [] : pieces(message.text);
		const math = parts.some((part) => 'math' in part);
		this.messages = [...this.messages.slice(1 - KEPT), { ...message, link, pieces: math ? parts : undefined }];
	}

	async join(name: string) {
		this.stage = { at: 'joining' };
		this.failed = undefined;
		try {
			await this.#connect(name);
		} catch (e) {
			console.error(e);
			const room = this.#room;
			this.#files?.stop();
			this.#files = undefined;
			this.#room = undefined;
			this.#desk = undefined;
			this.#speakers.clear();
			room?.disconnect();
			if (this.#gone) return;
			const stopped = e instanceof DOMException && e.name === 'AbortError';
			const problem = e instanceof Refused ? e.message : "couldn't get in. try again in a moment.";
			this.stage = { at: 'door', problem: stopped ? undefined : problem };
			return;
		}
		// What came while we connected. The prompt may still be waiting for an answer, or the camera for its first picture:
		// those go out as they come.
		if (this.#gone) return;
		await Promise.all([this.#publish(this.mic), this.#publish(this.camera)]);
		await this.#ready;
		if (this.#gone) return;
		if (this.blocked) this.failed = this.missing;
	}

	async #publish(track?: LocalTrack, room = this.stage.at === 'call' ? this.#room : undefined) {
		if (!track || !room) return;
		try {
			// The pauses in music are part of it.
			const music = track === this.mic && this.used.original && { dtx: false, audioPreset: kit.AudioPresets.musicHighQuality };
			await room.localParticipant.publishTrack(track, music || (track === this.mic ? { audioPreset: VOICE } : undefined));
		} catch (e) {
			console.error(e);
			// Better to say there is none than to look live while nobody hears us. A join that fails keeps what the door shows.
			if (this.stage.at === 'call') this.#drop(track);
		}
	}

	/** Gets our way in, however long the host takes to let us. */
	async #pass(name: string) {
		const { signal } = (this.#knocking = new AbortController());
		let ticket: string | undefined;
		for (;;) {
			const response = await fetch('/api/token', {
				method: 'POST',
				headers: { 'content-type': 'application/json' },
				body: JSON.stringify({ room: this.id, name, again: this.#last, host: this.#secret, wait: true, ticket }),
				signal
			}).catch(async (e) => {
				// The line may be cut while we hang on. We keep our place for a while.
				if (!ticket || signal.aborted) throw e;
				console.error(e);
			});
			signal.throwIfAborted();
			const refused = REFUSED[response?.status ?? 0];
			if (refused) throw new Refused(refused);
			if (response?.status === 202) {
				const first = !ticket;
				({ ticket } = await response.json());
				signal.throwIfAborted();
				this.stage = { at: 'waiting' };
				if (first) continue;
			} else if (response?.ok) {
				const pass = await response.json();
				signal.throwIfAborted();
				return pass;
			} else if (!ticket) throw new Error(`token: ${response?.status}`);
			// However quickly the server answers.
			await new Promise((later) => setTimeout(later, 1000));
			signal.throwIfAborted();
		}
	}

	stopWaiting() {
		this.#knocking?.abort();
	}

	async #connect(name: string) {
		await loaded;
		if (this.#gone) return;
		const { url, token } = await this.#pass(name);
		if (this.#gone) return;
		this.#knocking?.signal.throwIfAborted();
		if (this.stage.at === 'waiting') {
			// They may be looking at something else by now.
			new Audio(joined).play().catch(console.error);
			this.stage = { at: 'joining' };
		}
		this.#last = token;

		const keyProvider = new kit.ExternalE2EEKeyProvider();
		// The app reads the key as text too; bytes would be stretched another way.
		await keyProvider.setKey(this.key);
		if (this.#gone) return;
		anew();
		const room = new kit.Room({
			encryption: { keyProvider, worker: new E2EEWorker() },
			dataStream: { maxPayloadByteLength: MAX_FILE, maxOpenStreamsPerParticipant: 24 },
			adaptiveStream: true,
			dynacast: true,
			// The app uses two as well: with one, someone's picture sometimes froze at the start.
			singlePeerConnection: false,
			// For as long as the app. Without a connection each try fails at once, so it is the waits that add up.
			reconnectPolicy: { nextRetryDelayInMs: ({ elapsedMs, retryCount }) => (elapsedMs < 120_000 ? Math.min(300 * retryCount ** 2, 3000) : null) },
			// Small enough to fit beside the sound on a weak line. The same in the app.
			publishDefaults: { videoCodec: 'h264', videoSimulcastLayers: [new kit.VideoPreset(320, 180, 80_000, 12), new kit.VideoPreset(640, 360, 300_000, 20)] },
			audioOutput: { deviceId: this.used.audiooutput }
		});
		this.#room = room;
		this.#desk = new Desk(room.localParticipant);
		await room.setE2EEEnabled(true);
		const current = () => this.#room === room && !this.#gone;
		if (!current()) return void room.disconnect();
		this.#locked.clear();
		this.weak = false;

		const look = settledRoomUpdate(current, () => this.#look(room));
		for (const event of [
			kit.RoomEvent.ParticipantConnected,
			kit.RoomEvent.ParticipantDisconnected,
			kit.RoomEvent.ParticipantNameChanged,
			kit.RoomEvent.ParticipantAttributesChanged,
			kit.RoomEvent.TrackPublished,
			kit.RoomEvent.TrackUnpublished,
			kit.RoomEvent.LocalTrackPublished,
			kit.RoomEvent.LocalTrackUnpublished,
			kit.RoomEvent.TrackMuted,
			kit.RoomEvent.TrackUnmuted,
			kit.RoomEvent.ActiveSpeakersChanged,
			kit.RoomEvent.ParticipantEncryptionStatusChanged
		] as const)
			room.on(event, look);
		room
			.on(kit.RoomEvent.ParticipantConnected, ({ identity }) => {
				// Not when it was us who dropped.
				if (current() && !this.#dropped.delete(identity) && this.stage.at === 'call' && this.stage.back) new Audio(joined).play().catch(console.error);
			})
			.on(kit.RoomEvent.ParticipantDisconnected, ({ identity }) => {
				if (!current()) return;
				// When our own line starts over everyone goes, and right after it says so.
				queueMicrotask(() => (this.#adrift ? this.#dropped.add(identity) : this.#files?.left(identity)));
				this.#locked.delete(identity);
				// They may be right back, having kept none of what we told them.
				for (const map of [this.#answered, this.#told, this.#behind, this.#reacts]) map.delete(identity);
				this.#consent?.left(identity);
				this.#answer();
			})
			.on(kit.RoomEvent.ParticipantEncryptionStatusChanged, (_, who) => {
				if (who !== room.localParticipant) return;
				// The SDK updates its manager flag after emitting this event.
				queueMicrotask(() => { if (current()) this.#filesEncrypted = room.engine.e2eeManager?.isDataChannelEncryptionEnabled === true; });
			})
			.on(kit.RoomEvent.TrackSubscribed, look)
			.on(kit.RoomEvent.TrackUnsubscribed, (track) => {
				if (!current()) return;
				if (track.kind === kit.Track.Kind.Audio) this.#speakers.remove(track);
				look();
			})
			.on(kit.RoomEvent.EncryptionError, (e, who) => {
				console.error(e);
				if (current() && who) this.#check(room, who).catch(console.error);
			})
			.on(kit.RoomEvent.AudioPlaybackStatusChanged, () => { if (current()) this.silent = !room.canPlaybackAudio; })
			.on(kit.RoomEvent.LocalTrackUnpublished, ({ source, track }) => {
				if (source !== kit.Track.Source.ScreenShare) return;
				if (!this.shareChanging) this.#unshared = Date.now();
				// Our line starts over, and the SDK sends the screen itself anew: black until the picture is in its place.
				if (this.#still && this.#adrift) track!.mediaStreamTrack.enabled = false;
			})
			.on(kit.RoomEvent.LocalTrackPublished, async ({ source, track }) => {
				if (source !== kit.Track.Source.ScreenShare || !this.#still) return;
				try {
					await track!.sender!.replaceTrack(this.#still);
					track!.mediaStreamTrack.enabled = true;
				} catch (e) {
					console.error(e);
				}
			})
			// The host stops a share by taking away what allows it. The two come in any order.
			.on(kit.RoomEvent.ParticipantPermissionsChanged, (before, who) => {
				const could = (sources: number[] = []) => sources.includes(SCREEN_SHARE);
				if (!current() || who !== room.localParticipant || !could(before?.canPublishSources) || could(who.permissions?.canPublishSources)) return;
				if (this.sharing || this.shareChanging || Date.now() - this.#unshared < 1000) this.#fail('the host stopped your sharing.');
				if (this.sharing || this.shareChanging) this.#revokeShare(room);
			})
			.on(kit.RoomEvent.RoomMetadataChanged, () => { if (current()) this.#rules(room); })
			.on(kit.RoomEvent.ParticipantAttributesChanged, (_, who) => {
				if (who === room.localParticipant) this.#helps(room);
			})
			.on(kit.RoomEvent.ConnectionQualityChanged, (quality, who) => {
				if (current() && who === room.localParticipant) this.weak = bad(quality);
				else look();
			})
			.on(kit.RoomEvent.Reconnecting, () => {
				if (!current()) return;
				this.#files?.interrupt();
				this.stage = { at: 'call', back: false };
				// The wait for a screen to be back doesn't run while we can't see it.
				for (const { timer } of this.#aside.values()) clearTimeout(timer);
			})
			.on(kit.RoomEvent.Reconnected, () => {
				if (!current()) return;
				this.stage = { at: 'call', back: true };
				for (const id of this.#dropped) if (!room.remoteParticipants.has(id)) this.#files?.left(id);
				for (const [id, { name }] of this.#aside) this.#setAside(id, name);
				this.#look(room);
				// We may have missed lines, and others may have missed ours.
				this.#again();
				this.#consent?.away();
				this.#answer();
				if (this.hand) this.#sign({ up: this.hand });
				this.#askAgain(room);
				this.#whole(room);
			})
			.on(kit.RoomEvent.Disconnected, (reason) => { if (current()) this.#over(reason); });

		/** Someone, once we know them: what they say first can be here before the news that they are. */
		const met = (id: string) =>
			new Promise<Participant | undefined>((done) => {
				const known = () => room.remoteParticipants.get(id);
				if (known()) return done(known());
				const look = () => known() && stop();
				const stop = () => {
					clearTimeout(timer);
					room.off(kit.RoomEvent.ParticipantConnected, look);
					done(known());
				};
				const timer = setTimeout(stop, 5000);
				room.on(kit.RoomEvent.ParticipantConnected, look);
			});
		/** Takes short texts from people who are still in this call. */
		const listen = (topic: string, take: (text: string, from: Participant) => void) =>
			room.registerTextStreamHandler(topic, async (reader, { identity }) => {
				if (reader.info.attributes?.[NOTE]) return reject(reader);
				const text = await readText(reader, topic);
				if (text === undefined || this.#room !== room || this.#gone) return;
				const from = await met(identity);
				if (from && this.#room === room && !this.#gone && room.remoteParticipants.get(identity) === from) take(text, from);
			});
		listen(CHAT, (text, { identity: id, name }) => {
			this.#add({ id, name: name || 'someone', tint: this.#tint(id), text });
		});
		listen(WORDS, (text, { identity: id }) => {
			const phrase = readWords(text);
			if (!phrase || phrase.late) return;
			// A word or two said under someone else isn't worth reading.
			if (split(phrase.text).length <= 2 && this.others.some((person) => person.talking && person.id !== id)) return;
			this.said = add(this.said, { id, phrase, at: Date.now() });
			this.captioned = true;
			this.#sweep();
		});
		listen(REC, (text, from) => {
			const word = readRec(text);
			if (!word) return;
			const known = this.rec?.n;
			this.#answer(this.#consent?.hear(from.identity, 'host' in from.attributes, word));
			if (this.asked && this.rec?.n !== known) new Audio(joined).play().catch(console.error);
		});
		listen(SIGN, (text, { identity }) => {
			const sign = readSign(text);
			if (sign) this.#see(room, identity, sign);
		});

		const files: Files = this.#files = new Files(room, () => current() && this.stage.at === 'call' && this.stage.back,
			(file, peer) => {
				if (!current() || this.#files !== files) return;
				const name = peer ? room.remoteParticipants.get(peer)?.name || 'someone' : 'you';
				const live = $state(file);
				this.#add({ id: peer, name, tint: peer ? this.#tint(peer) : 0, text: '', file: live });
			},
			(peer, id, changes) => {
				if (this.#files !== files) return;
				// In place: a new message is a new card, and a click on its button would miss.
				const file = this.messages.find((message) => message.id === peer && message.file?.id === id)?.file;
				if (file) Object.assign(file, changes);
			}
		);
		for (const topic of [OFFER, REQUEST, CANCEL])
			room.registerTextStreamHandler(topic, (reader, { identity }) => { void files.control(topic, reader, identity).catch(console.error); });
		room.registerByteStreamHandler(BYTES, (reader, { identity }) => { void files.bytes(reader, identity).catch(console.error); });

		const glimpse = new Glimpse();
		// What goes out right now, which is a still picture while paused.
		const shared = (id: string) => {
			const screen = room.localParticipant.getTrackPublication(kit.Track.Source.ScreenShare);
			return this.#room === room && !this.#gone && screen?.trackSid === id && !screen.isMuted ? screen.track?.sender?.track ?? undefined : undefined;
		};
		room.registerTextStreamHandler(ASK, (reader, { identity }) => { void glimpse.answer(room, reader, identity, shared).catch(console.error); });
		room.registerByteStreamHandler(PIECE, (reader, { identity }) => { void this.#glimpses.take(reader, identity).catch(console.error); });

		room.registerTextStreamHandler(DRAW, (reader, { identity }) =>
			hear(reader, identity, (said) => this.#room === room && !this.#gone ? this.#hear(identity, said) : undefined).catch(console.error)
		);

		if (this.#gone) return;
		// Not only once our connection is up: the others' sound and picture are set up while it still is, and ours follows
		// right behind it. No earlier either, as livekit stops what it has had to hold for 15 s.
		room.once(kit.RoomEvent.SignalConnected, () => {
			if (!current()) return;
			this.#take(room);
			void this.#publish(this.mic, room);
			void this.#publish(this.camera, room);
		});
		// We pick what to take ourselves, see #take.
		await room.connect(url, token, { autoSubscribe: false });
		if (!current()) return void room.disconnect();
		this.#consent = new Consent(room.localParticipant.identity);
		this.#filesEncrypted = room.engine.e2eeManager?.isDataChannelEncryptionEnabled === true;
		this.stage = { at: 'call', back: true };
		this.#helps(room);
		this.#rules(room);
		this.#look(room);
		this.#asked = Date.now();
		this.#sign('ask');
		clearInterval(this.#listening);
		this.#listening = setInterval(() => this.#wait(room).catch(console.error), EVERY);
		this.#away.clear();
		this.#sizes.clear();
		this.#came.clear();
		this.#stopped.clear();
		this.#held.clear();
		this.heldBack = false;
		clearInterval(this.#sparing);
		this.#sparing = setInterval(() => this.#spare(room).catch(console.error), SPARE);
	}

	/** Waits longer for what someone sends if their sound has gaps. Pictures too: they freeze less, and lips stay with the words. */
	async #wait(room: Room) {
		if (this.#waitingForStats) return;
		this.#waitingForStats = true;
		try {
			for (const person of room.remoteParticipants.values()) {
				const waitFor = (delay: number | null) => {
					for (const { track } of person.trackPublications.values())
						if (track?.receiver && 'jitterBufferTarget' in track.receiver) track.receiver.jitterBufferTarget = delay;
				};
				const track = person.getTrackPublication(kit.Track.Source.Microphone)?.track;
				// Their picture has nothing to wait for then.
				if (!track) waitFor(null);
				const receiver = track?.receiver;
				if (!track || !receiver || !('jitterBufferTarget' in receiver)) continue;
				const report = await receiver.getStats().catch(() => undefined);
				const got = report && hearing(report);
				if (this.#room !== room || this.#gone) return;
				if (track.receiver !== receiver || person.getTrackPublication(kit.Track.Source.Microphone)?.track !== track) continue;
				const patience = this.#patience.get(track) ?? new Patience();
				this.#patience.set(track, patience);
				waitFor(patience.next(got?.heard, got?.trip ?? 0, performance.now(), got?.id));
			}
		} finally {
			this.#waitingForStats = false;
		}
	}

	/** Looks for another way to the server as soon as this one is silent. */
	#quiet(room: Room, stats?: RTCStatsReport) {
		const much = [...stats?.values() ?? []].reduce((sum, stat) => sum + (stat.type === 'candidate-pair' ? stat.bytesReceived + stat.responsesReceived : 0), 0);
		const now = performance.now();
		const { at, steady } = this.#reached;
		if (much !== this.#reached.much) this.#reached = { much, at: now, steady: now - at < STEADY ? steady + 1 : 0 };
		// With nothing but those answers, one may get lost.
		else if (much && now - at > (steady > 4 ? SILENT : 2 * SILENT)) {
			this.#reached = { much, at: Infinity, steady: 0 };
			(room.engine.pcManager as { onLost?: () => void } | undefined)?.onLost?.();
		}
	}

	/** Has the server stop pictures while the sound needs the line to itself. */
	async #spare(room: Room) {
		if (this.#sparingNow) return;
		this.#sparingNow = true;
		try {
			const people = [...room.remoteParticipants.values()];
			this.#lately = people.find((person) => person.isSpeaking)?.identity ?? this.#lately;
			const stats = await room.engine.pcManager?.subscriber?.getStats();
			if (this.#room !== room || this.#gone) return;
			this.#quiet(room, stats);
			const got = new Map([...stats?.values() ?? []].filter((stat) => stat.type === 'inbound-rtp').map((stat) => [stat.trackIdentifier, stat]));
			const pictures = new Map<string, RemoteTrackPublication>();
			const line = [...got.values()].reduce((sum, stat) => sum + stat.bytesReceived + (stat.headerBytesReceived ?? 0), 0);
			const heard = people.flatMap((person) => [...person.trackPublications.values()].flatMap((track) => {
				const stat = got.get(track.track?.receiver?.track.id);
				if (track.source === kit.Track.Source.Microphone)
					return stat ? [['sound', person.identity, Math.max(0, stat.concealedSamples - stat.silentConcealedSamples) || 0, stat.totalSamplesReceived ?? 0, (stat.packetsReceived ?? 0) * SAMPLES, stat.jitterBufferEmittedCount ?? 0]] : [];
				if (track.kind !== kit.Track.Kind.Video || !track.track) return [];
				pictures.set(track.trackSid, track);
				if (track.source === kit.Track.Source.Camera) this.#follow(track, stat?.framesReceived ?? 0);
				const rank = track.source === kit.Track.Source.ScreenShare ? 2 : person.identity === this.#lately ? 1 : 0;
				return [['picture', track.trackSid, person.identity, rank, stat?.nackCount ?? 0, stat?.packetsReceived ?? 0, stat?.framesDecoded ?? 0, +(this.#glimpsed?.id === track.trackSid && !!this.#glimpse && this.#glimpses.slow)]];
			}));
			const [away, small, middle] = spare(performance.now(), [['line', line], ...heard]);
			for (const [id, track] of pictures) {
				const size = small.has(id) ? 180 : middle.has(id) || this.little ? 360 : 0;
				if (size !== (this.#sizes.get(id) ?? 0)) {
					if (size) track.setVideoDimensions({ width: size * 16 / 9, height: size });
					else track.setVideoQuality(kit.VideoQuality.HIGH);
					this.#sizes.set(id, size);
				}
				if (away.has(id) !== this.#away.has(id)) track.setEnabled(!away.has(id));
			}
			const stopped = new Set([...pictures.keys()].filter((id) => performance.now() - (this.#came.get(id)?.at ?? Infinity) >= STOPPED));
			const changed = [...pictures.keys()].some((id) => away.has(id) !== this.#away.has(id) || stopped.has(id) !== this.#stopped.has(id));
			this.#away = away;
			this.#stopped = stopped;
			this.#peek(room, away, (id) => got.get(pictures.get(id)?.track?.receiver?.track.id)?.framesDecoded ?? 0);
			if (changed) this.#look(room);
			const ways = [...pictures].flatMap(([id, { track }]): [RTCRtpReceiver, Way][] => (track?.receiver ? [[track.receiver, away.has(id) ? 'once' : 'whole']] : []));
			if (room.engine.pcManager) await get(room.engine.pcManager, new Map(ways));
			await this.#hold(room);
		} finally {
			this.#sparingNow = false;
		}
	}

	/** A picture we don't ask for as it isn't on show hasn't stopped. */
	#follow(track: RemoteTrackPublication, frames: number) {
		const hidden = track.isMuted || (!track.isEnabled && !this.#away.has(track.trackSid));
		if (hidden || !frames || frames !== this.#came.get(track.trackSid)?.frames) this.#came.set(track.trackSid, { frames, at: performance.now() });
	}

	/** Holds our own pictures back while our voice breaks up on its way out. */
	async #hold(room: Room) {
		const ours = [kit.Track.Source.Microphone, kit.Track.Source.Camera, kit.Track.Source.ScreenShare]
			.map((source, rank) => ({ source, rank, track: room.localParticipant.getTrackPublication(source)?.track }))
			.map((ours) => ({ ...ours, sender: ours.track?.sender }))
			.filter(({ sender }) => sender);
		// The large sizes of our camera get lost first, and are heard of the soonest. Held back they only tell what was before.
		let again = 0, packets = 0;
		for (const stats of await Promise.all(ours.map(({ sender }) => sender!.getStats())))
			for (const stat of stats.values()) {
				if (stat.type === 'outbound-rtp' && stat.kind === 'audio') {
					again = stat.retransmittedPacketsSent ?? 0;
					packets = stat.packetsSent - again;
				}
				if (stat.type !== 'remote-inbound-rtp' || this.#reports.get(stat.id) === stat.timestamp) continue;
				this.#reports.set(stat.id, stat.timestamp);
				if (this.#held.size && stat.kind !== 'audio') continue;
				this.#sent.all += 1000;
				this.#sent.lost += Math.round(1000 * (stat.fractionLost ?? 0));
			}
		if (this.#room !== room || this.#gone) return;
		const pictures = ours.filter(({ source }) => source !== kit.Track.Source.Microphone);
		const [none, small, middle] = spare(performance.now(), [['sound', 'us', this.#sent.lost, this.#sent.all, again, packets], ...pictures.map(({ source, rank }) => ['picture', source, 'us', rank, 0, 0, 0, 0])], true);
		for (const { source, sender, track } of pictures) {
			const gentle = source === kit.Track.Source.Camera && small.has(source);
			if (gentle) this.#gentle = performance.now();
			const full = source === kit.Track.Source.Camera && performance.now() - this.#gentle < FULL;
			const most = none.has(source) ? 0 : small.has(source) || (full && middle.has(source)) ? 1 : middle.has(source) ? 2 : 3;
			if (most === 3 && !this.#held.delete(source)) continue;
			if (most < 3) this.#held.add(source);
			const how = sender!.getParameters();
			// The smallest comes first.
			const [least] = how.encodings ?? [];
			if (source === kit.Track.Source.Camera) this.#least ??= least?.maxBitrate;
			const rate = gentle ? GENTLE : source === kit.Track.Source.Camera ? this.#least : least?.maxBitrate;
			// The SDK turns off those that nobody watches. They stay off.
			const wanted = (track as LocalVideoTrack)['subscribedCodecs']?.[0]?.qualities;
			const sends = how.encodings.map((_, i) => i < most && wanted?.find(({ quality }: { quality: number }) => quality === i)?.enabled !== false);
			if (!least || (least.maxBitrate === rate && !how.encodings.some((size, i) => size.active !== sends[i]))) continue;
			how.encodings.forEach((size, i) => (size.active = sends[i]));
			least.maxBitrate = rate;
			await sender!.setParameters(how);
		}
		const ways = pictures.map(({ source, sender }): [RTCRtpSender, Way] =>
			[sender!, none.has(source) ? 'none' : small.has(source) ? 'once' : 'whole']);
		if (room.engine.pcManager) await send(room.engine.pcManager, new Map(ways));
		this.heldBack = none.has(kit.Track.Source.Camera);
	}

	#helps(room: Room) {
		const helps = room.localParticipant.attributes.cohost === 'yes';
		if (helps === this.helps) return;
		this.helps = this.promoted = helps;
		if (helps) setTimeout(() => (this.promoted = false), 10_000);
		else this.waiting = [];
		this.#knocks = -1;
		this.#rules(room);
	}

	#rules(room: Room) {
		const door = readDoor(room.metadata);
		this.shut = door.locked;
		this.waits = waits(this.id, door);
		this.show = door.show ?? 'anyone';
		const allowed = shows(door, room.localParticipant.identity, this.leads);
		if (!allowed && this.mayShare && (this.sharing || this.shareChanging)) this.#revokeShare(room);
		this.mayShare = allowed;
		if (!this.leads || (door.knocks === this.#knocks && this.waits)) return;
		this.#knocks = door.knocks;
		if (this.waits) this.#queue();
		else this.waiting = [];
	}

	/**
	 * Finds out whether our key opens what someone sends. One bad packet doesn't say so, but if it
	 * doesn't, nothing is ever decoded. The app does the same.
	 */
	async #check(room: Room, who: Participant) {
		const id = who.identity;
		const current = () => this.#room === room && !this.#gone && room.remoteParticipants.get(id) === who;
		if (this.#checking.has(who)) return;
		this.#checking.add(who);
		try {
			while (current()) {
				await new Promise((done) => setTimeout(done, 1000));
				if (!current()) return;
				const tracks = [...who.trackPublications.values()].map(({ track }) => track?.getRTCStatsReport());
				const stats = (await Promise.all(tracks)).flatMap((report) => [...(report?.values() ?? [])]);
				if (!current()) return;
				if (stats.some(decoded)) {
					this.#locked.delete(id);
					break;
				}
				this.#locked.add(id);
			}
		} finally {
			this.#checking.delete(who);
		}
	}

	/** Gives those without a place theirs, in turn. */
	turn() {
		this.#order = [...this.#order.slice(this.places), ...this.#order.slice(0, this.places)];
		this.#look(this.#room!);
	}

	/**
	 * Takes only what is encrypted. Whoever runs the server, or knows the room without the key,
	 * could otherwise join in unencrypted and look like anyone else.
	 */
	#take(room: Room) {
		const tracks = [...room.remoteParticipants.values()].flatMap((person) =>
			[...person.trackPublications.values()].map((publication) => ({ publication, participantId: person.identity })));
		const plan = subscriptions(tracks, this.#screenSid, kit.Track.Source.ScreenShare, kit.Track.Source.ScreenShareAudio);
		this.#screenSid = plan.screen;
		// Release the previous screen before subscribing to the next.
		for (const entry of tracks) {
			const track = entry.publication;
			if (track.isDesired && !plan.wants(entry)) track.setSubscribed(false);
		}
		const audio = new Set<Track>();
		for (const entry of tracks) {
			if (!plan.wants(entry)) continue;
			const track = entry.publication;
			if (!track.isDesired) track.setSubscribed(true);
			if (track.isSubscribed && track.track?.kind === kit.Track.Kind.Audio) audio.add(track.track);
		}
		this.#speakers.sync(audio);
	}

	/** Two who began at once both have their screen up. The lower id stays, for everyone alike. */
	#giveWay(room: Room) {
		const winner = () =>
			room.localParticipant.isScreenShareEnabled &&
			[...room.remoteParticipants.values()].find(
				(person) => person.identity < room.localParticipant.identity && person.getTrackPublication(kit.Track.Source.ScreenShare)?.isEncrypted
			);
		if (this.#crossed || !winner()) return;
		this.#crossed = setTimeout(() => {
			this.#crossed = undefined;
			const other = this.#room === room && winner();
			if (!other) return;
			this.#fail(`${other.name || 'someone'} is sharing already, so yours didn't start.`);
			this.#revokeShare(room);
		}, CROSSED);
	}

	/** The lowest nobody here has, as in the app. */
	#tint(id: string) {
		const had = this.#tints.get(id);
		if (had) return had;
		const taken = new Set(this.#tints.values());
		let tint = 1;
		while (taken.has(tint)) tint++;
		this.#tints.set(id, tint);
		return tint;
	}

	#look(room: Room) {
		if (this.#room !== room || this.#gone) return;
		for (const id of this.#tints.keys()) if (!room.remoteParticipants.has(id)) this.#tints.delete(id);
		this.#take(room);
		this.#lookAtUs();
		this.#tidy(room);
		this.#giveWay(room);
		const us = room.localParticipant.identity;
		const hands = new Map([...this.#hands].filter(([id]) => room.remoteParticipants.has(id)));
		this.#hands = new Map(hands);
		if (this.hand) hands.set(us, this.hand);
		const ranks = rank(hands);
		const signed = (id: string): Signed => {
			const { react, at } = this.#reacts.get(id) ?? { at: 0 };
			if (Date.now() - at < REACTS_FOR) return { sign: react };
			return hands.has(id) ? { sign: 'hand', rank: hands.size > 1 ? ranks.get(id) : undefined } : {};
		};
		this.signed = signed(us);
		const person = (p: Participant): Person => {
			const camera = p.getTrackPublication(kit.Track.Source.Camera);
			const screen = this.#screenSid ? p.trackPublications.get(this.#screenSid) : undefined;
			return {
				id: p.identity,
				name: p.name || 'someone',
				video: visiblePicture(camera),
				away: !!camera && (this.#away.has(camera.trackSid) || this.#stopped.has(camera.trackSid)),
				off: !camera || camera.isMuted,
				screen: visiblePicture(screen),
				muted: !p.isMicrophoneEnabled,
				talking: p.isSpeaking && p.isMicrophoneEnabled,
				voice: loudness(p),
				tint: this.#tint(p.identity),
				host: 'host' in p.attributes,
				helps: p.attributes.cohost === 'yes',
				open: [...p.trackPublications.values()].some((track) => !track.isEncrypted),
				weak: bad(p.connectionQuality),
				...signed(p.identity)
			};
		};
		const here = [...room.remoteParticipants.values()]
			.sort((a, b) => (a.joinedAt?.getTime() ?? 0) - (b.joinedAt?.getTime() ?? 0))
			.map(person);
		const talking = here.filter((person) => person.talking).map((person) => person.id);
		// Whoever wants to talk gets a place too, and keeps it.
		const first = [...talking, ...this.#hands.keys()];
		for (const id of first) this.#heard.set(id, Date.now());
		const order = [...new Set([...this.#order, ...here.map((person) => person.id)])];
		const found = new Map(here.map((person) => [person.id, person]));
		this.#order = forward(order.filter((id) => found.has(id)), first, this.#heard, this.places);
		this.others = this.#order.map((id) => found.get(id)!);
		if (this.others.length) {
			const known = this.#who.size;
			for (const { name } of room.remoteParticipants.values()) if (name) this.#who.add(name);
			// The link that is always ours has its own place.
			if (this.#who.size > known && mine()?.room !== this.id && !spaces().some((space) => roomOf(space) === this.id)) visited(this.id, this.key, [...this.#who]);
			this.met = true;
			this.aloneClosed = false;
		}
		this.sharing = room.localParticipant.isScreenShareEnabled;
		if (!this.sharing && !this.#adrift) this.#goOn();
		const sound = room.localParticipant.getTrackPublication(kit.Track.Source.ScreenShareAudio);
		this.shareSound = sound && (this.shareSound ?? true);
		this.screen = room.localParticipant.getTrackPublication(kit.Track.Source.ScreenShare)?.track;
		this.talking = room.localParticipant.isSpeaking && this.micOn;
		this.voice = loudness(room.localParticipant);
		const now = this.talking ? [...talking, 'us'] : talking;
		if (!now.includes(this.talker!)) this.talker = now[0] ?? this.talker;
		this.#watchTurn();
	}

	#over(reason?: DisconnectReason) {
		// A join that failed says so itself.
		if (this.stage.at !== 'call') return;
		this.#stop();
		this.stage =
			reason === kit.DisconnectReason.CLIENT_INITIATED
				? { at: 'over', title: 'you left', detail: 'the link still works if you want back in.', scene: 'left' }
				: reason === kit.DisconnectReason.PARTICIPANT_REMOVED
					// Two can be hosts of a space, and neither keeps the other out.
					? this.hosting
						? { at: 'over', title: 'you were removed', detail: "another host took you out of it. it's your space too, so you can go back in.", scene: 'removed' }
						: { at: 'over', title: 'you were removed', detail: 'whoever started the call took you out of it.', scene: 'removed', out: true }
					: reason === kit.DisconnectReason.ROOM_DELETED
					? { at: 'over', title: 'the call was closed', detail: '', scene: 'empty' }
					: {
							at: 'over',
							title: 'connection lost',
							detail: "it dropped, and couldn't get back in.",
							scene: 'lost'
						};
	}

	hear() {
		this.#room?.startAudio();
	}

	leave() {
		this.#files?.stop();
		this.#unlock();
		this.#room?.disconnect();
	}

	/** Nobody else can once we are gone, unless a space has another host there. Someone we removed would walk back in, though. */
	#unlock() {
		const { locked, removed } = readDoor(this.#room?.metadata);
		const alone = this.others.length && !this.others.some((person) => person.host);
		if (this.stage.at === 'call' && this.hosting && locked && !removed.length && alone) this.lock(false);
	}

	/** Straight back into the call, as we were in it. */
	again(name: string) {
		const { mic, camera } = this.#off;
		this.crowd = undefined;
		this.#ready = this.#prepare({ mic, camera });
		return this.join(name);
	}

	/** The page is going away. */
	close() {
		this.#gone = true;
		this.stopWaiting();
		this.#unlock();
		this.#room?.disconnect();
		this.#stop();
	}

	#stop() {
		this.#files?.stop();
		this.#files = undefined;
		this.#filesEncrypted = false;
		this.#turn++;
		this.starting = false;
		this.#off = { mic: !!this.mic && (!this.micOn || this.held), camera: !!this.camera && !this.cameraOn };
		this.mic?.stop();
		this.camera?.stop();
		this.mic = this.camera = undefined;
		// Or they would come back on when plugged in again.
		this.#unplugged.clear();
		this.micOn = this.cameraOn = this.sharing = this.held = false;
		this.lift();
		this.screen = undefined;
		this.#screenSid = undefined;
		this.#unpeek();
		this.shareChanging = this.#shareRevoked = false;
		this.#goOn();
		this.strokes = [];
		this.done = [];
		this.#pages.clear();
		this.#behind.clear();
		this.putDown();
		this.captioned = false;
		this.#shared.clear();
		for (const { timer } of this.#aside.values()) clearTimeout(timer);
		this.#aside.clear();
		this.#answered.clear();
		clearInterval(this.#listening);
		clearInterval(this.#sparing);
		clearTimeout(this.#sweeping);
		clearTimeout(this.#crossed);
		this.#crossed = undefined;
		this.said = [];
		this.rec = this.#consent = this.#no = undefined;
		clearTimeout(this.#floor?.timer);
		this.#floor = this.hand = undefined;
		this.#talked = 0;
		clearTimeout(this.#asking);
		this.signed = {};
		this.raised = '';
		this.silent = false;
		this.#dropped.clear();
		for (const map of [this.#hands, this.#reacts, this.#told]) map.clear();
		this.others = [];
		this.met = false;
		this.aloneClosed = false;
		this.#speakers.clear();
		this.#room = undefined;
		this.#desk = undefined;
	}
}
