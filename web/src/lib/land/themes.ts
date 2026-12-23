/** The app's own four, crates/app/src/theme.rs, each with a sky. Every name is a color on the page. */
export const THEMES = {
	dusk: { you: '#8cc4f0', ana: '#f2cf8a', ben: '#9fdcc0', priya: '#f3b4c6', coral: '#f59b86', dark: '#11181f', ink: '#eaf2fc', paper: '#eaf2fc', base: '#27475e', tile: '#1d384b', s1: '#f3b4c6', s2: '#f59b86', s3: '#f2cf8a' },
	moss: { you: '#c3e07f', ana: '#f2cf8a', ben: '#8fd6c9', priya: '#f3b4c6', coral: '#f7a288', dark: '#121d17', ink: '#eef6ee', paper: '#eef6ee', base: '#2b4a3a', tile: '#1d3529', s1: '#f2e9a0', s2: '#f2cf8a', s3: '#f7a288' },
	ember: { you: '#ffc76e', ana: '#a8d8f0', ben: '#c9e08a', priya: '#f7a9c4', coral: '#ff9f8f', dark: '#1f110f', ink: '#fdf0e8', paper: '#ffe2a8', base: '#59302a', tile: '#3e1f1b', s1: '#ff9f8f', s2: '#f7a9c4', s3: '#ffe2a8' },
	mocha: { you: '#89b4fa', ana: '#f9e2af', ben: '#a6e3a1', priya: '#f5c2e7', coral: '#fab387', dark: '#11111b', ink: '#cdd6f4', paper: '#cdd6f4', base: '#1e1e2e', tile: '#181825', s1: '#f5c2e7', s2: '#fab387', s3: '#f9e2af' }
};

export type Theme = keyof typeof THEMES;
