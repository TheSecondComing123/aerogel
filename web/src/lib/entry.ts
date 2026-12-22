// Who may come into a call. There are no accounts: whoever started it holds a secret the room is
// named after, so the server can tell them apart without remembering anything.
import { createHash } from 'node:crypto';
import type { Door } from './door.ts';

/** The room a host's secret belongs to. The app's crates/app/src/link.rs names it the same way. */
export function roomOf(secret: string): string {
	// 80 bits: nobody finds another secret for the same room.
	return createHash('sha256').update(secret).digest('hex').slice(0, 20);
}

/** Why someone can't come in. `before` is who an earlier token made them, if they have one. */
export function refusal(door: Door, before: string | undefined, host: boolean) {
	if (host) return;
	if (before && door.removed.includes(before)) return { status: 403, message: 'you were removed' };
	// A token alone doesn't mean they were in it: anyone can ask for a spare one before the lock.
	if (door.locked && !(before && door.inside.includes(before))) return { status: 423, message: 'the call is locked' };
}
