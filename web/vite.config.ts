import adapter from '@sveltejs/adapter-node';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

export default defineConfig({
	plugins: [
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},

			adapter: adapter(),

			// The page holds the key to the call, so nothing from elsewhere runs in it, and it talks
			// to nobody but us and the call server, which hooks.server.ts adds.
			csp: {
				directives: {
					'default-src': ['self'],
					// For rules.wasm.
					'script-src': ['self', 'wasm-unsafe-eval'],
					'connect-src': ['self'],
					'worker-src': ['self', 'blob:'],
					'media-src': ['self', 'blob:', 'mediastream:'],
					// Stills of a shared screen are blobs.
					'img-src': ['self', 'data:', 'blob:'],
					// Vite puts KaTeX's smallest font in its stylesheet.
					'font-src': ['self', 'data:'],
					'style-src': ['self', 'unsafe-inline'],
					'object-src': ['none'],
					'base-uri': ['none'],
					'form-action': ['self'],
					'frame-ancestors': ['none']
				}
			}
		})
	]
});
