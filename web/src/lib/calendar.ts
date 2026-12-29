/** A call as an event for any calendar, made here so that nobody else sees the link. The app's is crates/app/src/calendar.rs. */
const HOUR = 3_600_000;

/** Half an hour from the next full hour on. They move it to when they mean. */
export function event(link: string, now: number) {
	const from = (Math.floor(now / HOUR) + 1) * HOUR;
	const time = (at: number) => new Date(at).toISOString().replace(/[-:]|\.\d+/g, '');
	const lines = [
		'BEGIN:VCALENDAR',
		'VERSION:2.0',
		'PRODID:-//aerogel//call//EN',
		'BEGIN:VEVENT',
		`UID:${now}@${new URL(link).hostname}`,
		`DTSTAMP:${time(now)}`,
		`DTSTART:${time(from)}`,
		`DTEND:${time(from + HOUR / 2)}`,
		'SUMMARY:aerogel call',
		`LOCATION:${link}`,
		`URL:${link}`,
		`DESCRIPTION:${link}`,
		'END:VEVENT',
		'END:VCALENDAR'
	];
	return lines.map((line) => `${line}\r\n`).join('');
}

export function save(link: string) {
	download(event(link, Date.now()), 'text/calendar', 'aerogel-call.ics');
}

/** When a space is, on the clock where it was made, so it stays at four when the clocks change. As the app's `When`. */
export type When = {
	/** The first day, from 1970, and the minute of it. */
	day: number;
	minute: number;
	lasts: number;
	repeat: 'never' | 'daily' | 'weekly' | 'monthly';
	/** The last day, if there is one. */
	until?: number;
	/** Where that clock is. */
	zone?: string;
};

/** The day, counted from 1970, and the minute of it, on some clock. */
type Local = [day: number, minute: number];

export const zoneHere = () => Intl.DateTimeFormat().resolvedOptions().timeZone;

/** What a clock in `zone` says at `ms`. One we don't know is read as ours. */
export function clockIn(zone: string | undefined, ms: number): Local {
	const read = (timeZone?: string) => new Intl.DateTimeFormat('en-US', { timeZone, hourCycle: 'h23', year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric' }).formatToParts(ms);
	let parts;
	try {
		parts = read(zone);
	} catch {
		parts = read();
	}
	const of = (type: string) => Number(parts.find((part) => part.type === type)!.value);
	const minutes = Date.UTC(of('year'), of('month') - 1, of('day'), of('hour'), of('minute')) / 60_000;
	return [Math.floor(minutes / 1440), ((minutes % 1440) + 1440) % 1440];
}

const date = (day: number) => new Date(day * 86_400_000);
const WEEKDAYS = ['sunday', 'monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday'];
const MONTHS = ['january', 'february', 'march', 'april', 'may', 'june', 'july', 'august', 'september', 'october', 'november', 'december'];
const weekday = (day: number) => WEEKDAYS[date(day).getUTCDay()];
export const dateWords = (day: number) => `${date(day).getUTCDate()} ${MONTHS[date(day).getUTCMonth()]}`;
export const clock = (minute: number) => `${((Math.floor(minute / 60) + 11) % 12) + 1}:${String(minute % 60).padStart(2, '0')} ${minute < 720 ? 'am' : 'pm'}`;

export function minutesWords(minutes: number) {
	const count = (n: number, unit: string) => `${n} ${unit}${n === 1 ? '' : 's'}`;
	const [hours, rest] = [Math.floor(minutes / 60), minutes % 60];
	return [hours && count(hours, 'hour'), (rest || !hours) && count(rest, 'minute')].filter(Boolean).join(' ');
}

export function on(when: When, day: number) {
	const regular = {
		never: day === when.day,
		daily: true,
		weekly: (day - when.day) % 7 === 0,
		// A month without that day is left out, as calendars do.
		monthly: date(day).getUTCDate() === date(when.day).getUTCDate()
	}[when.repeat];
	return regular && day >= when.day && (when.until === undefined || day <= when.until);
}

/** The day of the one that is on, or comes next. One may go on past midnight. */
export function next(when: When, [today, minute]: Local) {
	// The 31st can be two months away.
	for (let day = Math.max(today - 1, when.day); day < Math.max(today, when.day) + 800; day++)
		if (on(when, day) && (day - today) * 1440 + when.minute + when.lasts > minute) return day;
}

/** Said where the clock isn't ours. */
const place = (when: When) => (when.zone && when.zone !== zoneHere() ? `, ${when.zone.split('/').pop()!.replaceAll('_', ' ').toLowerCase()} time` : '');

/** When the next one is, and how many minutes until it starts: below zero, it is on. Nothing once it's over. */
export function coming(when: When, ms: number) {
	const now = clockIn(when.zone, ms);
	const day = next(when, now);
	if (day === undefined) return;
	const away = day - now[0];
	const name = away <= 0 ? 'today' : away === 1 ? 'tomorrow' : away < 7 ? weekday(day) : dateWords(day);
	return { words: `${name} at ${clock(when.minute)}${place(when)}`, minutes: away * 1440 + when.minute - now[1] };
}

export function whenWords(when: When) {
	const day = {
		never: dateWords(when.day),
		daily: 'every day',
		weekly: `every ${weekday(when.day)}`,
		monthly: `day ${date(when.day).getUTCDate()} of every month`
	}[when.repeat];
	const until = when.until !== undefined && when.repeat !== 'never' ? `, until ${dateWords(when.until)}` : '';
	return `${day} at ${clock(when.minute)}${place(when)}, for ${minutesWords(when.lasts)}${until}`;
}

/** Letters that mean something in such a file, and lines of at most 75 bytes. */
function text(name: string, words: string) {
	const bytes = new TextEncoder();
	let [all, line] = ['', 0];
	for (const letter of `${name}:${words.replace(/\\/g, '\\\\').replace(/;/g, '\\;').replace(/,/g, '\\,').replace(/[\r\n]/g, ' ')}`) {
		const wide = bytes.encode(letter).length;
		if (line + wide > 75) {
			all += '\r\n ';
			line = 1;
		}
		line += wide;
		all += letter;
	}
	return all;
}

/** A space, over the one of it that is in the calendar already. `sent` counts how often it went there. */
export function spaceEvent(space: { id: string; name: string; sent: number }, when: When, link: string, now: number) {
	const zone = when.zone ?? zoneHere();
	const two = (n: number) => String(n).padStart(2, '0');
	const at = (minute: number) => {
		const day = date(when.day + Math.floor(minute / 1440));
		return `TZID=${zone}:${day.getUTCFullYear()}${two(day.getUTCMonth() + 1)}${two(day.getUTCDate())}T${two(Math.floor(minute / 60) % 24)}${two(minute % 60)}00`;
	};
	// How many, not until when: that would have to be in another time zone.
	let count = 0;
	for (let day = when.day; when.until !== undefined && day <= when.until; day++) count += +on(when, day);
	const lines = [
		'BEGIN:VCALENDAR',
		'VERSION:2.0',
		'PRODID:-//aerogel//call//EN',
		'BEGIN:VEVENT',
		`UID:${space.id}@${new URL(link).hostname}`,
		`SEQUENCE:${space.sent}`,
		`DTSTAMP:${new Date(now).toISOString().replace(/[-:]|\.\d+/g, '')}`,
		`DTSTART;${at(when.minute)}`,
		`DTEND;${at(when.minute + when.lasts)}`,
		...(when.repeat === 'never' ? [] : [`RRULE:FREQ=${when.repeat.toUpperCase()}${when.until === undefined ? '' : `;COUNT=${count}`}`]),
		text('SUMMARY', space.name),
		text('LOCATION', link),
		text('URL', link),
		text('DESCRIPTION', link),
		'END:VEVENT',
		'END:VCALENDAR'
	];
	return lines.map((line) => `${line}\r\n`).join('');
}

/** Hands a file to the browser to keep. */
export function download(text: string, type: string, name: string) {
	const href = URL.createObjectURL(new Blob([text], { type }));
	Object.assign(document.createElement('a'), { href, download: name }).click();
	// Safari is still reading it.
	setTimeout(() => URL.revokeObjectURL(href), 10_000);
}
