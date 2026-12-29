import assert from 'node:assert/strict';
import { test } from 'node:test';
import { clockIn, coming, spaceEvent, type When, whenWords } from './calendar.ts';

const DAY = 86_400_000;

test('when a space is, in words', () => {
	// 13 december 2026 is a sunday, and day 20800.
	const noon = (day: number) => day * DAY + 17 * 3_600_000;
	assert.deepEqual(clockIn('America/New_York', noon(20_800)), [20_800, 720]);
	assert.deepEqual(clockIn('No/Such_Zone', 0), clockIn(undefined, 0));
	const when: When = { day: 20_800, minute: 960, lasts: 30, repeat: 'weekly', zone: 'America/New_York' };
	const there = Intl.DateTimeFormat().resolvedOptions().timeZone === 'America/New_York' ? '' : ', new york time';
	assert.equal(whenWords(when), `every sunday at 4:00 pm${there}, for 30 minutes`);
	assert.equal(whenWords({ ...when, repeat: 'monthly', lasts: 90, until: 20_900 }), `day 13 of every month at 4:00 pm${there}, for 1 hour 30 minutes, until 23 march`);
	assert.equal(whenWords({ ...when, repeat: 'never', lasts: 60, until: 20_900 }), `13 december at 4:00 pm${there}, for 1 hour`);
	assert.deepEqual(coming(when, noon(20_800)), { words: `today at 4:00 pm${there}`, minutes: 240 });
	assert.deepEqual(coming(when, noon(20_800) + 250 * 60_000), { words: `today at 4:00 pm${there}`, minutes: -10 }, 'it is on');
	assert.deepEqual(coming(when, noon(20_800) + 5 * 3_600_000), { words: `13 december at 4:00 pm${there}`.replace('13', '20'), minutes: 7 * 1440 - 60 });
	assert.equal(coming(when, noon(20_806))?.words, `tomorrow at 4:00 pm${there}`);
	assert.equal(coming(when, noon(20_802))?.words, `sunday at 4:00 pm${there}`);
	assert.equal(coming({ ...when, repeat: 'never' }, noon(20_801)), undefined, "it's over");
	assert.equal(coming({ ...when, until: 20_807 }, noon(20_808)), undefined);
	// One that started before midnight is still on after it.
	assert.equal(coming({ ...when, minute: 1430, lasts: 60, repeat: 'never' }, noon(20_801) - 11.5 * 3_600_000)?.minutes, -40);
});

test('a space goes to a calendar as the app sends it', () => {
	const when: When = { day: 20_800, minute: 1410, lasts: 60, repeat: 'weekly', until: 20_815, zone: 'America/New_York' };
	const link = 'https://call.example.com/r/0123456789abcdef0123#ABCDEFGHIJKLMNOPQRSTUV';
	const event = spaceEvent({ id: 'abcdefgh2345', name: 'chess, club; \\ of ours\n', sent: 2 }, when, link, 1_798_035_005_000);
	assert.deepEqual(event.split('\r\n'), [
		'BEGIN:VCALENDAR',
		'VERSION:2.0',
		'PRODID:-//aerogel//call//EN',
		'BEGIN:VEVENT',
		'UID:abcdefgh2345@call.example.com',
		'SEQUENCE:2',
		'DTSTAMP:20261223T141005Z',
		'DTSTART;TZID=America/New_York:20261213T233000',
		'DTEND;TZID=America/New_York:20261214T003000',
		'RRULE:FREQ=WEEKLY;COUNT=3',
		'SUMMARY:chess\\, club\\; \\\\ of ours ',
		'LOCATION:https://call.example.com/r/0123456789abcdef0123#ABCDEFGHIJKLMNOPQR',
		' STUV',
		'URL:https://call.example.com/r/0123456789abcdef0123#ABCDEFGHIJKLMNOPQRSTUV',
		'DESCRIPTION:https://call.example.com/r/0123456789abcdef0123#ABCDEFGHIJKLMNO',
		' PQRSTUV',
		'END:VEVENT',
		'END:VCALENDAR',
		''
	]);
	assert.ok(!spaceEvent({ id: 'a', name: 'n', sent: 0 }, { ...when, repeat: 'never', until: undefined }, link, 0).includes('RRULE'));
	for (const line of spaceEvent({ id: 'a', name: 'é'.repeat(60), sent: 0 }, when, link, 0).split('\r\n')) assert.ok(Buffer.byteLength(line) <= 75);
});
