// APK Peek — one version number in every file.
//
//   node scripts/version.mjs          checks that every file has the same version (fails if not)
//   node scripts/version.mjs 1.2.0    writes the new version into every file at once
//
// package.json is the source; these must match it:
//   src-tauri/tauri.conf.json · src-tauri/Cargo.toml · src-tauri/Cargo.lock · src/js/app.js (APP_VERSION)
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const at = (p) => join(root, p);
const PLACES = [
  ['package.json', /^(\s*"version":\s*")([^"]+)(")/m],
  ['src-tauri/tauri.conf.json', /^(\s*"version":\s*")([^"]+)(")/m],
  ['src-tauri/Cargo.toml', /(\[package\][^[]*?\nversion\s*=\s*")([^"]+)(")/],
  ['src-tauri/Cargo.lock', /(\nname = "apkpeek"\nversion = ")([^"]+)(")/],
  ['src/js/app.js', /(const APP_VERSION=')([^']+)(')/],
];
const SEMVER = /^\d+\.\d+\.\d+$/;
const want = process.argv[2];

if (want) {
  if (!SEMVER.test(want)) { console.error(`✗ Version must look like 1.2.0 — got: ${want}`); process.exit(1); }
  for (const [file, re] of PLACES) {
    const text = readFileSync(at(file), 'utf8');
    if (!re.test(text)) { console.error(`✗ No version found in ${file}`); process.exit(1); }
    writeFileSync(at(file), text.replace(re, `$1${want}$3`));
    console.log(`✓ ${file} → ${want}`);
  }
  process.exit(0);
}

const main = JSON.parse(readFileSync(at('package.json'), 'utf8')).version;
let bad = 0;
if (!SEMVER.test(main)) { console.error(`✗ Invalid version in package.json: ${main}`); bad++; }
for (const [file, re] of PLACES) {
  const m = readFileSync(at(file), 'utf8').match(re);
  const v = m ? m[2] : '(missing)';
  if (v === main) console.log(`✓ ${file}: ${v}`);
  else { console.error(`✗ ${file}: ${v} — should be ${main}`); bad++; }
}
if (bad) { console.error(`\nVersions differ. Fix them or run:  node scripts/version.mjs ${main}`); process.exit(1); }
console.log(`\n✓ every file is on version ${main}`);
