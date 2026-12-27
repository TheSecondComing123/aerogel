// Faked: the server. The events are fired in the order the SDK fires them on a full reconnect.
import { tick } from './env.mjs';
let sounds = 0; globalThis.Audio = class { async play() { sounds++; } };
const { Call } = await import('../../../web/src/lib/call.svelte.ts');
const kit = await import('./fake-kit.mjs');
const call = new Call('abcdefgh', 'k'.repeat(22));
await call.prepare(); await call.join('guest'); await tick();
const room = kit.Room.last, E = kit.RoomEvent;
const ann = { identity: 'ann', name: 'ann', attributes: {}, trackPublications: new Map(), getTrackPublication() {}, joinedAt: new Date() };
room.remoteParticipants.set('ann', ann);
const offer = JSON.stringify({ id: crypto.randomUUID(), name: 'notes.pdf', size: 5, mime: 'application/pdf', sha256: 'a'.repeat(64) });
room.streams['file-offer']({ info: { encryptionType: 1, size: offer.length }, withAbortSignal: () => (async function* () { yield offer; })() }, { identity: 'ann' });
await tick();
console.log('before:', call.messages.map((m) => m.file.name + ' ' + m.file.state).join());
sounds = 0;
// handleRestarting: everyone is "disconnected", then Reconnecting
room.remoteParticipants.clear(); room.emit(E.ParticipantDisconnected, ann); room.emit(E.Reconnecting);
// Reconnected, then the buffered ParticipantConnected for whoever is still there
room.remoteParticipants.set('ann', ann); room.emit(E.Reconnected); room.emit(E.ParticipantConnected, ann); await tick();
console.log('after our own reconnect, ann still here:', call.others.map((p) => p.name).join(), '| file:', call.messages[0].file.state, '| join sounds:', sounds);
console.log('download ->', await call.download(call.messages[0]) ?? '', call.failed);
process.exit(0);
