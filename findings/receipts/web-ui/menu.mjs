import { beside, people, withShare } from '../../../web/src/lib/layout.ts';
// Tile.svelte byName(): menu x = left of the name button = tile.x + 8; .menu max-width: 260px
const show = (label, W, boxes) => boxes.forEach((b, i) => { if (b.x + 8 + 260 > W) console.log(label, 'tile', i, 'x', Math.round(b.x), 'w', Math.round(b.w), 'menu right edge', Math.round(b.x + 268), '> window', W); });
// desktop, a shared screen: the people column is at the right edge
show('share 1280x700', 1280, withShare(4, 1280, 700, 1).slice(1));
// phone, grid of people
show('phone 375x600', 375, people(5, 375, 600, 1));
