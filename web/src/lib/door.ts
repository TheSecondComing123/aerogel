/** Kept as the room's metadata, so it is gone when the room is. */
export type Door = { locked: boolean; removed: string[] };

export function readDoor(metadata?: string): Door {
	try {
		const door = JSON.parse(metadata || '{}');
		return { locked: door.locked === true, removed: Array.isArray(door.removed) ? door.removed : [] };
	} catch {
		return { locked: false, removed: [] };
	}
}
