/** Kept as the room's metadata, so it is gone when the room is. */
export type Door = {
	locked: boolean;
	removed: string[];
	/** Who was in the call when it was locked. Only they can come back while it is. */
	inside: string[];
};

/** What someone about to join is told. `ours` if they started it or were in it. */
export function crowd({ here, locked, full }: { here: number; locked: boolean; full: boolean }, ours = false) {
	if (locked && !ours) return 'this call is locked';
	if (full) return 'this call is full';
	if (!here) return "nobody's here yet";
	return here === 1 ? '1 person is here' : `${here} people are here`;
}

const list = (value: unknown) => (Array.isArray(value) ? value : []);

export function readDoor(metadata?: string): Door {
	try {
		const door = JSON.parse(metadata || '{}');
		return { locked: door.locked === true, removed: list(door.removed), inside: list(door.inside) };
	} catch {
		return { locked: false, removed: [], inside: [] };
	}
}
