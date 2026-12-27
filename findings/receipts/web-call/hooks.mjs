import { createRequire, stripTypeScriptTypes } from 'node:module';
import { readFileSync } from 'node:fs';
import { fileURLToPath, pathToFileURL } from 'node:url';
const WEB = fileURLToPath(new URL('../../../web', import.meta.url));
const require = createRequire(WEB + '/package.json');
const { compileModule } = require('svelte/compiler');
const stub = (code) => 'data:text/javascript,' + encodeURIComponent(code);
export async function resolve(spec, ctx, next) {
	if (spec.endsWith('?worker')) return { url: stub('export default class {}'), shortCircuit: true };
	if (spec.endsWith('.m4a')) return { url: stub('export default "x"'), shortCircuit: true };
	// call.svelte.ts gets the real SDK, except that Room and the key provider are ours (see fake-kit.mjs)
	if (spec === 'livekit-client' && ctx.parentURL?.endsWith('call.svelte.ts')) return { url: new URL('./fake-kit.mjs', import.meta.url).href, shortCircuit: true };
	if (spec === 'livekit-client' || spec.startsWith('svelte'))
		return next(spec, { ...ctx, parentURL: pathToFileURL(WEB + '/x.js').href });
	return next(spec, ctx);
}
export async function load(url, ctx, next) {
	if (url.endsWith('.svelte.ts')) {
		const js = stripTypeScriptTypes(readFileSync(fileURLToPath(url), 'utf8'), { mode: 'transform' });
		return { format: 'module', source: compileModule(js, { filename: 'call.svelte.js', generate: 'client' }).js.code, shortCircuit: true };
	}
	return next(url, ctx);
}
