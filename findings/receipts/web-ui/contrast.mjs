// Colors from app.css and Chat.svelte: links (--accent) on a message, others' (ink 8%) and ours (accent 24%).
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const [base, ink, accent] = ['#27475e', '#eaf2fc', '#8cc4f0'].map(rgb);
const over = (top, a) => top.map((c, i) => c * a + base[i] * (1 - a));
const light = (c) => c.map((v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((s, v, i) => s + v * [0.2126, 0.7152, 0.0722][i], 0);
const ratio = (a, b) => ((x) => (x[1] + 0.05) / (x[0] + 0.05))([light(a), light(b)].sort((x, y) => x - y)).toFixed(2);
console.log('link in their message', ratio(accent, over(ink, 0.08)), '| in ours', ratio(accent, over(accent, 0.24)), '| wanted 4.5');
