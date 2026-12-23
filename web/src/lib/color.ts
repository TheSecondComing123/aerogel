/** The color of someone, from app.css. Past the last one others share theirs, but nobody has ours. */
export const color = (tint: number) => `var(--person-${tint && ((tint - 1) % 5) + 1})`;
