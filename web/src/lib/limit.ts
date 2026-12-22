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
