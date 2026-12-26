import { rich } from './rules.ts';

/** Plain text on the wire, a small and deliberately non-nesting formatting subset. */
export type Run = { kind: 'text' | 'bold' | 'italic' | 'code'; text: string } | { kind: 'link'; text: string; href: string };
export type Block = { kind: 'text'; runs: Run[] } | { kind: 'list'; items: Run[][] };

export function safeChatLink(href: string): string | undefined {
	if (!/^https?:\/\//i.test(href) || /[\s\p{Cc}]/u.test(href)) return;
	try {
		const url = new URL(href);
		if (['http:', 'https:'].includes(url.protocol) && !url.username && !url.password) return url.href;
	} catch {
		return;
	}
}

const KINDS = { t: 'text', b: 'bold', i: 'italic', c: 'code' } as const;

/** As it was written until the rules are here, or if they can't run. */
export function chatBlocks(text: string): Block[] {
	const pieces = rich(text);
	if (!pieces) return [{ kind: 'text', runs: [{ kind: 'text', text }] }];
	const lines: { item: boolean; runs: Run[] }[] = [{ item: false, runs: [] }];
	for (const [n, [kind, piece]] of pieces.entries()) {
		const line = lines.at(-1)!;
		if (kind === '-') line.item = true;
		else if (kind === 'l') {
			const href = safeChatLink(pieces[n + 1][1]);
			line.runs.push(href ? { kind: 'link', text: piece, href } : { kind: 'text', text: piece });
		} else if (kind in KINDS) {
			for (const [i, part] of piece.split('\n').entries()) {
				if (i) lines.push({ item: false, runs: [] });
				if (part) lines.at(-1)!.runs.push({ kind: KINDS[kind as keyof typeof KINDS], text: part });
			}
		}
	}
	const blocks: Block[] = [];
	for (const { item, runs } of lines) {
		const last = blocks.at(-1);
		if (item) {
			if (last?.kind === 'list') last.items.push(runs);
			else blocks.push({ kind: 'list', items: [runs] });
		} else if (last?.kind === 'text') last.runs.push({ kind: 'text', text: '\n' }, ...runs);
		else blocks.push({ kind: 'text', runs });
	}
	return blocks;
}

export type Edit = { text: string; start: number; end: number };

export function markActive(text: string, start: number, end: number, mark: string) {
	return start >= mark.length && text.slice(start - mark.length, start) === mark && text.slice(end, end + mark.length) === mark
		&& (mark !== '*' || (text[start - 2] !== '*' && text[end + 1] !== '*'));
}

export function editMark(text: string, start: number, end: number, mark: string): Edit {
	for (const other of ['**', '*', '`']) {
		if (other === mark || !markActive(text, start, end, other)) continue;
		const removed = editMark(text, start, end, other);
		return editMark(removed.text, removed.start, removed.end, mark);
	}
	const selected = text.slice(start, end);
	if (markActive(text, start, end, mark)) {
		const from = start - mark.length;
		return { text: text.slice(0, from) + selected + text.slice(end + mark.length), start: from, end: end - mark.length };
	}
	const from = start + mark.length;
	return { text: text.slice(0, start) + mark + selected + mark + text.slice(end), start: from, end: end + mark.length };
}

export function editList(text: string, start: number, end: number): Edit {
	const from = start ? text.lastIndexOf('\n', start - 1) + 1 : 0;
	const next = text.indexOf('\n', end > start ? end - 1 : end);
	const to = next === -1 ? text.length : next;
	const lines = text.slice(from, to).split('\n');
	const remove = lines.every((line) => line.startsWith('- '));
	const changed = lines.map((line) => remove ? line.slice(2) : line.startsWith('- ') ? line : '- ' + line).join('\n');
	return { text: text.slice(0, from) + changed + text.slice(to), start: start === end ? from + changed.length : from, end: from + changed.length };
}

export function editLink(text: string, start: number, end: number): Edit {
	const label = text.slice(start, end) || 'link';
	const before = `[${label}](`;
	const at = start + before.length;
	return { text: text.slice(0, start) + before + 'https://)' + text.slice(end), start: at, end: at + 8 };
}
