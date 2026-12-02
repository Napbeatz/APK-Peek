// APK Peek — copies what the interface needs to work offline into src/vendor/:
//   - the Lucide icons used in src/ (found automatically)  →  src/vendor/glyphs.js
//   - the IBM Plex Sans Arabic font                          →  src/vendor/fonts/ + fonts.css
// Run after npm ci:   npm run vendor
// Fails if the interface uses an icon name that Lucide doesn't have.
import { mkdirSync, copyFileSync, writeFileSync, readFileSync, existsSync, rmSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const nm = (...p) => join(root, 'node_modules', ...p);
const src = join(root, 'src');
const out = join(src, 'vendor');
rmSync(out, { recursive: true, force: true });
mkdirSync(join(out, 'fonts'), { recursive: true });

// ---- icons: every data-ic="name" and ic('name') in the interface
const used = new Set();
const maybe = new Set(); // names in option tables: kept only if Lucide has them
const scan = (dir) => {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    const p = join(dir, e.name);
    if (e.isDirectory()) { if (e.name !== 'vendor') scan(p); continue; }
    if (!/\.(html|js)$/.test(e.name)) continue;
    const text = readFileSync(p, 'utf8');
    for (const m of text.matchAll(/data-ic="([a-z0-9-]+)"/g)) used.add(m[1]);
    for (const m of text.matchAll(/\bic\('([a-z0-9-]+)'\)/g)) used.add(m[1]);
    for (const m of text.matchAll(/icon:'([a-z0-9-]+)'/g)) used.add(m[1]);
    for (const m of text.matchAll(/\bic\(([^()]*)\)/g)) for (const q of m[1].matchAll(/'([a-z0-9-]+)'/g)) maybe.add(q[1]);
    for (const m of text.matchAll(/\[\s*'[a-z]+',\s*'[A-Za-z]+',\s*'([a-z0-9-]+)'\s*\]/g)) maybe.add(m[1]);
  }
};
scan(src);
const iconsDir = nm('lucide-static', 'icons');
for (const n of maybe) if (existsSync(join(nm('lucide-static', 'icons'), `${n}.svg`))) used.add(n);
const glyphs = {};
const missing = [];
for (const name of [...used].sort()) {
  const f = join(iconsDir, `${name}.svg`);
  if (!existsSync(f)) { missing.push(name); continue; }
  const svg = readFileSync(f, 'utf8');
  const inner = svg.slice(svg.indexOf('>', svg.indexOf('<svg')) + 1, svg.lastIndexOf('</svg>'));
  glyphs[name] = inner.replace(/<!--[\s\S]*?-->/g, '').replace(/\s*\n\s*/g, '').replace(/\s+\/>/g, '/>').trim();
}
if (missing.length) {
  console.error(`✗ Icons not found in Lucide: ${missing.join(', ')}`);
  process.exit(1);
}
writeFileSync(join(out, 'glyphs.js'), `/* Lucide icons — ISC License, https://lucide.dev */\n'use strict';\nconst GLYPHS=${JSON.stringify(glyphs)};\n`);

// ---- font: Arabic and Latin, 4 weights
const fontDir = nm('@fontsource', 'ibm-plex-sans-arabic', 'files');
const ranges = {
  arabic: 'U+0600-06FF, U+0750-077F, U+0870-088E, U+0890-0891, U+0897-08E1, U+08E3-08FF, U+200C-200E, U+2010-2011, U+204F, U+2E41, U+FB50-FDFF, U+FE70-FE74, U+FE76-FEFC, U+102E0-102FB, U+10E60-10E7E, U+10EC2-10EC4, U+10EFC-10EFF, U+1EE00-1EEF1',
  latin: 'U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA, U+02DC, U+0304, U+0308, U+0329, U+2000-206F, U+20AC, U+2122, U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD',
};
let css = '';
for (const weight of [400, 500, 600, 700]) {
  for (const [subset, range] of Object.entries(ranges)) {
    const file = `ibm-plex-sans-arabic-${subset}-${weight}-normal.woff2`;
    copyFileSync(join(fontDir, file), join(out, 'fonts', file));
    css += `@font-face{font-family:"IBM Plex Sans Arabic";font-style:normal;font-display:swap;font-weight:${weight};src:url(fonts/${file}) format("woff2");unicode-range:${range}}\n`;
  }
}
writeFileSync(join(out, 'fonts.css'), css);
console.log(`✓ ${Object.keys(glyphs).length} icons + font ready in src/vendor`);
