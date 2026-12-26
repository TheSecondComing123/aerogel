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

// 2*3*4 and 2**3**4 are sums.
function inline(text: string): Run[] {
	const runs: Run[] = [];
	let at = 0;
	for (const match of text.matchAll(/`([^`\n]+)`|(?<!\d)\*\*(?!\s)([^*\n]+)(?<!\s)\*\*(?!\d)|(?<![\da-z*])\*(?!\s)([^*\n]+)(?<!\s)\*(?![\da-z*])|\[([^\]\n]+)\]\(([^)\n]+)\)/giu)) {
		const [all, code, bold, italic, label, href] = match;
		if (match.index > at) runs.push({ kind: 'text', text: text.slice(at, match.index) });
		if (code !== undefined) runs.push({ kind: 'code', text: code });
		else if (bold !== undefined) runs.push({ kind: 'bold', text: bold });
		else if (italic !== undefined) runs.push({ kind: 'italic', text: italic });
		else {
			const safe = safeChatLink(href);
			runs.push(safe ? { kind: 'link', text: label, href: safe } : { kind: 'text', text: all });
		}
		at = match.index + all.length;
	}
	if (at < text.length) runs.push({ kind: 'text', text: text.slice(at) });
	return runs;
}

export function chatBlocks(text: string): Block[] {
	const blocks: Block[] = [];
	let plain: string[] = [];
	const flush = () => {
		if (plain.length) blocks.push({ kind: 'text', runs: inline(plain.join('\n')) });
		plain = [];
	};
	for (const line of text.split('\n')) {
		if (!line.startsWith('- ') || !line.slice(2).trim()) { plain.push(line); continue; }
		flush();
		const last = blocks.at(-1);
		if (last?.kind === 'list') last.items.push(inline(line.slice(2)));
		else blocks.push({ kind: 'list', items: [inline(line.slice(2))] });
	}
	flush();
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
