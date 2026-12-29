import type { Room } from 'livekit-client';

type Manager = NonNullable<Room['engine']['pcManager']>;

/** How a picture goes: not at all, once, or with what got lost sent again. */
export type Way = 'none' | 'once' | 'whole';

const parts = (sdp: string) => sdp.split(/^(?=m=)/m).map((text) => ({ text, id: /^a=mid:(\S*)/m.exec(text)?.[1] ?? '' }));
const LOST = /^a=rtcp-fb:\d+ nack\r?\n/gm;
const again = (part: string, on: boolean) => {
	if (!on) return part.replace(LOST, '');
	return part.match(LOST) ? part : part.replace(/^a=rtcp-fb:(\d+) nack pli(\r?\n)/gm, 'a=rtcp-fb:$1 nack$2$&');
};

/** What the server said, as if it had asked for each picture its way, by its part. */
export function said(sdp: string, pictures: Map<string, Way>) {
	return parts(sdp).map(({ text, id }) => {
		const way = pictures.get(id);
		if (!way) return text;
		// A part we send in is one it receives in. Those we get are never stopped here, as they would be gone for good.
		return again(text, way === 'whole').replace(/^a=(?:recvonly|inactive)/m, way === 'none' ? 'a=inactive' : 'a=recvonly');
	}).join('');
}

/** An answer with these sizes of each picture off. One that doesn't say so turns them on. */
export function sized(answer: string, off: Map<string, string[]>) {
	return parts(answer).map(({ text, id }) => text.replace(/^(a=simulcast:recv )(\S*)/m, (all, start, sizes: string) => {
		const none = off.get(id);
		return none ? start + sizes.split(';').map((size) => size.replace('~', '')).map((size) => (none.includes(size) ? '~' : '') + size).join(';') : all;
	})).join('');
}

/**
 * Has our pictures go out their way. With all its sizes off a picture still sends again what the server asks for, up to
 * megabits a second for as long as 8 s: while few packets arrive the server doesn't say how they do, and the browser
 * goes on as if the line were as good as before. Only the browser hears of this. To the server nothing changes, and what
 * it answers later is put right the next time.
 */
export async function send(manager: Manager, pictures: Map<RTCRtpSender, Way>) {
	const pc: RTCPeerConnection = manager.publisher['pc'];
	const ours = () => pc.getTransceivers().filter(({ mid, sender }) => mid && pictures.has(sender));
	const wanted = () => said(pc.remoteDescription?.sdp ?? '', new Map(ours().map(({ mid, sender }) => [mid!, pictures.get(sender)!])));
	if (wanted() === (pc.remoteDescription?.sdp ?? '')) return;
	// Not in the middle of an offer to the server.
	const unlock = await manager.publisher['offerLock'].lock();
	try {
		if (pc.signalingState !== 'stable' || !pc.remoteDescription) return;
		const off = new Map(ours().map(({ mid, sender }) => [mid!, sender.getParameters().encodings.filter(({ active }) => !active).map(({ rid }) => rid ?? '')]));
		const sdp = sized(wanted(), off);
		await pc.setLocalDescription(await pc.createOffer());
		// A picture added or dropped meanwhile, and the last answer no longer fits. Left open, no offer to the server could follow.
		await pc.setRemoteDescription({ type: 'answer', sdp }).catch(async (error) => {
			await pc.setLocalDescription({ type: 'rollback' });
			throw error;
		});
	} finally {
		unlock();
	}
}

/**
 * Asks for what got lost of others' pictures or not. Of one that just went we would go on asking for 2 s, and what
 * comes takes the room of the sound.
 */
export async function get(manager: Manager, pictures: Map<RTCRtpReceiver, Way>) {
	const pc: RTCPeerConnection | undefined = manager.subscriber?.['pc'];
	const wanted = () => said(pc?.remoteDescription?.sdp ?? '', new Map(pc!.getTransceivers().filter(({ mid, receiver }) => mid && pictures.has(receiver))
		.map(({ mid, receiver }) => [mid!, pictures.get(receiver)!])));
	if (!pc?.remoteDescription || wanted() === pc.remoteDescription.sdp) return;
	// Nor an offer of the server's.
	const unlock = await manager['remoteOfferLock'].lock();
	try {
		if (pc.signalingState !== 'stable') return;
		await pc.setRemoteDescription({ type: 'offer', sdp: wanted() });
		await manager.subscriber!.createAndSetAnswer();
	} finally {
		unlock();
	}
}
