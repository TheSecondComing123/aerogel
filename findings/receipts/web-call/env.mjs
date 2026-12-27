// Fake browser: devices that can be plugged and unplugged, and tracks that know if they are live.
import { register } from 'node:module';
register('./hooks.mjs', import.meta.url);
export const devices = { audioinput: ['mic1'], videoinput: ['cam1'] };
export const opened = [];
export class Track extends EventTarget {
	constructor(kind, deviceId) { super(); Object.assign(this, { kind, deviceId, readyState: 'live', enabled: true, muted: false, id: kind + opened.length, label: deviceId }); opened.push(this); }
	stop() { this.readyState = 'ended'; }
	getSettings() { return { deviceId: this.deviceId, width: 1280, height: 720 }; }
	getConstraints() { return { deviceId: this.deviceId }; }
	async applyConstraints() {}
	unplug() { this.readyState = 'ended'; this.dispatchEvent(new Event('ended')); }
}
globalThis.MediaStreamTrack = Track;
globalThis.MediaStream = class { constructor(t = []) { this.t = t; } getTracks() { return this.t; } getAudioTracks() { return this.t.filter((x) => x.kind === 'audio'); } getVideoTracks() { return this.t.filter((x) => x.kind === 'video'); } };
const media = {
	async getUserMedia(c) {
		const out = [];
		for (const [kind, key] of [['audio', 'audioinput'], ['video', 'videoinput']]) {
			if (!c[key === 'audioinput' ? 'audio' : 'video']) continue;
			if (!devices[key].length) throw Object.assign(new Error('Requested device not found'), { name: 'NotFoundError' });
			out.push(new Track(kind, devices[key][0]));
		}
		return new MediaStream(out);
	},
	async enumerateDevices() { return Object.entries(devices).flatMap(([kind, ids]) => ids.map((deviceId) => ({ kind, deviceId, label: deviceId, groupId: deviceId }))); },
	getSupportedConstraints: () => ({}), addEventListener() {}, removeEventListener() {},
};
const store = () => { const m = new Map(); return { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => m.set(k, String(v)), removeItem: (k) => m.delete(k) }; };
const set = (k, v) => Object.defineProperty(globalThis, k, { value: v, configurable: true, writable: true });
set('window', Object.assign(new EventTarget(), { RTCRtpScriptTransform: 1 }));
set('document', Object.assign(new EventTarget(), { createElement: () => ({ append() {}, remove() {} }), visibilityState: 'visible' }));
set('navigator', { mediaDevices: media, userAgent: 'Mozilla/5.0 (Macintosh) Chrome/140.0', platform: 'MacIntel' });
set('RTCRtpSender', class {});
set('localStorage', store()); set('sessionStorage', store());
set('Audio', class { async play() {} });
set('fetch', async (url) => ({ ok: true, status: 200, json: async () => (url === '/api/token' ? { url: 'wss://x', token: 't' } : {}) }));
export const tick = () => new Promise((r) => setTimeout(r, 50));
