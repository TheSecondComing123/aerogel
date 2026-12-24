/** Kept as the room's metadata, so it is gone when the room is. */
export type Door = {
	locked: boolean;
	removed: string[];
	/** Who was in the call when it was locked. Only they can come back while it is. */
	inside: string[];
	/** What the host said about waiting to be let in, which wins over the room's name. */
	waits?: boolean;
	/** Who was let in, or was there when waiting was turned on. */
	admitted: string[];
	/** Who may show their screen besides the host, if not anyone: nobody (`hosts`), or one person. */
	show?: string;
	/** Another number whenever the queue changes, so the host looks. */
	knocks: number;
};

/** Whether people wait to be let in. A call can say so before it exists only by its name, and no
 * other room starts with a w. */
export const waits = (room: string, door: Door) => door.waits ?? room.startsWith('w');

/** Whether someone may show their screen. */
export const shows = (door: Door, id: string, host: boolean) => host || !door.show || door.show === id;

/** What someone about to join is told. */
export function crowd({ here, full }: { here: number; full: boolean }) {
	if (full) return 'this call is full';
	if (!here) return "nobody's here yet";
	return here === 1 ? '1 person is here' : `${here} people are here`;
}

const list = (value: unknown) => (Array.isArray(value) ? value : []);

export function readDoor(metadata?: string): Door {
	try {
		const door = JSON.parse(metadata || '{}');
		return {
			locked: door.locked === true,
			removed: list(door.removed),
			inside: list(door.inside),
			...(typeof door.waits === 'boolean' && { waits: door.waits }),
			admitted: list(door.admitted),
			...(typeof door.show === 'string' && door.show && { show: door.show }),
			knocks: Number(door.knocks) || 0
		};
	} catch {
		return { locked: false, removed: [], inside: [], admitted: [], knocks: 0 };
	}
}
