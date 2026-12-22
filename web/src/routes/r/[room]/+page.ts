import { error } from '@sveltejs/kit';
import { ROOM } from '#lib/link.ts';
import type { PageLoad } from './$types';

// The key is only known in the browser.
export const ssr = false;

export const load: PageLoad = ({ params }) => {
	if (!ROOM.test(params.room)) error(404, 'not a call link');
};
