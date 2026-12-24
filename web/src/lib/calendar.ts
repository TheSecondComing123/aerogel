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
	const href = URL.createObjectURL(new Blob([event(link, Date.now())], { type: 'text/calendar' }));
	Object.assign(document.createElement('a'), { href, download: 'aerogel-call.ics' }).click();
	// Safari is still reading it.
	setTimeout(() => URL.revokeObjectURL(href), 10_000);
}
