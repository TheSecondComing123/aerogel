/** What one connection has to itself: an IPv4 address, or the first half of an IPv6 one. */
export function network(address: string) {
	if (!address.includes(':')) return address;
	// Node can report an IPv4 peer as IPv4-mapped IPv6; count both forms together.
	try {
		const canonical = new URL(`http://[${address.split('%')[0]}]/`).hostname.slice(1, -1);
		const mapped = /^::ffff:([0-9a-f]+):([0-9a-f]+)$/.exec(canonical);
		if (mapped) {
			const [hi, lo] = mapped.slice(1).map((part) => parseInt(part, 16));
			return [hi >> 8, hi & 255, lo >> 8, lo & 255].join('.');
		}
		const [start, end] = canonical.split('::').map((part) => part.split(':').filter(Boolean));
		const zeros = end ? Array(8 - start.length - end.length).fill('0') : [];
		return [...start, ...zeros, ...(end ?? [])].slice(0, 4).join(':');
	} catch {
		return address;
	}
}

/** Counts requests by address. True means too many. */
export function limiter(most: number, within: number) {
	const seen = new Map<string, number[]>();
	let swept = 0;
	return (address: string, now = Date.now()) => {
		const recent = (times: number[]) => times.filter((time) => now - time < within);
		if (now - swept > within) {
			swept = now;
			for (const [who, times] of seen) if (!recent(times).length) seen.delete(who);
		}
		const times = recent(seen.get(address) ?? []);
		if (times.length >= most) return true;
		seen.set(address, [...times, now]);
		return false;
	};
}
