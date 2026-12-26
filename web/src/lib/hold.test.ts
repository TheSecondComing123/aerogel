import assert from 'node:assert/strict';
import test from 'node:test';
import { said, sized } from './hold.ts';

const audio = 'm=audio 9 UDP 111\r\na=mid:0\r\na=recvonly\r\na=rtcp-fb:111 nack\r\n';
const video = 'm=video 9 UDP 96\r\na=mid:1\r\na=recvonly\r\na=rtcp-fb:96 nack\r\na=rtcp-fb:96 nack pli\r\na=simulcast:recv q;h;f\r\n';
const sdp = 'v=0\r\n' + audio + video;

test('only the picture that has to go stops, and comes back as it was', () => {
	const none = said(sdp, new Map([['1', 'none']]));
	assert.ok(none.includes(audio));
	assert.match(none, /a=mid:1\r\na=inactive\r\na=rtcp-fb:96 nack pli\r\n/);
	const once = said(none, new Map([['1', 'once']]));
	assert.match(once, /a=mid:1\r\na=recvonly\r\na=rtcp-fb:96 nack pli\r\n/);
	assert.equal(said(once, new Map([['1', 'whole']])), sdp);
	assert.equal(said(sdp, new Map([['1', 'whole']])), sdp);
});

test('sizes that are off stay off', () => {
	const off = sized(sdp, new Map([['1', ['h', 'f']]]));
	assert.match(off, /a=simulcast:recv q;~h;~f\r\n/);
	assert.equal(sized(off, new Map([['1', []]])), sdp);
});
