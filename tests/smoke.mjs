// APK Peek — interface check in real Chrome, with the Windows side replaced by demo data.
//   npm ci && npm run vendor && node tests/smoke.mjs
//   SHOTS=docs/screenshots node tests/smoke.mjs   → also saves the README screenshots
import { createServer } from 'node:http';
import { readFileSync, existsSync, mkdirSync } from 'node:fs';
import { join, dirname, extname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const demo = JSON.parse(readFileSync(join(root, 'tests', 'fixtures', 'demo.json'), 'utf8'));
const SHOTS = process.env.SHOTS ? join(root, process.env.SHOTS) : null;
const SHOTS_TMP = process.env.SHOTS_TMP; // extra pictures for checking by eye
if (SHOTS) mkdirSync(SHOTS, { recursive: true });

const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.png': 'image/png', '.woff2': 'font/woff2' };
const server = createServer((req, res) => {
  const p = join(root, 'src', decodeURIComponent(new URL(req.url, 'http://x').pathname).replace(/^\/$/, '/index.html'));
  if (!p.startsWith(join(root, 'src')) || !existsSync(p)) { res.writeHead(404); return res.end(); }
  res.writeHead(200, { 'content-type': types[extname(p)] || 'application/octet-stream' });
  res.end(readFileSync(p));
}).listen(0);
const url = `http://127.0.0.1:${server.address().port}/`;

const chromePath = ['/usr/bin/google-chrome', '/usr/bin/google-chrome-stable', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
const browser = await chromium.launch({ executablePath: chromePath, args: ['--force-device-scale-factor=1'] });
let failures = 0;
const check = (ok, msg) => { console.log(`${ok ? '✓' : '✗'} ${msg}`); if (!ok) failures++; };

// The Windows side, faked: every command the interface calls.
const mock = (demo) => {
  const byPath = Object.fromEntries(demo.items.map((i) => [i.path, i]));
  const calls = (window.__calls = []);
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        calls.push([cmd, args]);
        switch (cmd) {
          case 'pick_folder': return demo.folder;
          case 'pick_files': return demo.items.slice(0, 2).map((i) => i.path);
          case 'list_packages':
            if (window.__scan) await window.__scan(args);
            if (window.__missing) throw 'missing';
            return args.paths[0] === demo.folder ? demo.items.map((i) => i.path) : args.paths;
          case 'inspect': await new Promise((r) => setTimeout(r, 15)); return JSON.parse(JSON.stringify(byPath[args.path]));
          case 'icon': return byPath[args.path].icon;
          case 'rename_file': return args.path.replace(/[^\\]+$/, args.name + args.path.match(/\.[^.]+$/)[0]);
          case 'launch_items': return [];
          case 'check_update': return null;
          case 'export_icons': return { count: args.paths.length, failed: 0, folder: 'D:\\Icons' };
          case 'save_icon': return 'D:\\Icons\\x.png';
          default: return null;
        }
      },
    },
    event: { listen: async (name, fn) => { (window.__on ||= {})[name] = fn; return () => {}; } },
    window: { getCurrentWindow: () => ({ isMaximized: async () => true, onResized: async () => {}, minimize() {}, toggleMaximize() {}, close() {}, startDragging() {} }) },
  };
};

async function page(lang, theme = 'dark') {
  const ctx = await browser.newContext({ viewport: { width: 1360, height: 860 }, locale: lang === 'ar' ? 'ar-SA' : 'en-US', colorScheme: theme });
  const pg = await ctx.newPage();
  const errors = [];
  pg.on('pageerror', (e) => errors.push(String(e)));
  pg.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  await pg.addInitScript(mock, demo);
  await pg.addInitScript((l) => localStorage.setItem('ap.lang', JSON.stringify(l)), lang);
  await pg.goto(url);
  return { pg, errors, ctx };
}

// ---------------- Arabic
{
  const { pg, errors, ctx } = await page('ar');
  check(await pg.evaluate(() => document.documentElement.dir) === 'rtl', 'Arabic interface is right-to-left');
  check((await pg.textContent('.drop-home h2')).includes('اسحب'), 'home screen shows the drop hint');
  if (SHOTS) await pg.screenshot({ path: join(SHOTS, 'home-ar.png') });

  await pg.click('#btnFolder');
  await pg.waitForFunction((n) => document.querySelectorAll('#grid .tile').length === n && !document.querySelector('#grid .sk'), demo.items.length, { timeout: 10000 });
  check(true, `folder opened: ${demo.items.length} files read`);
  const filters = await pg.$$eval('#filters .fchip', (b) => Object.fromEntries(b.map((x) => [x.dataset.f, +x.querySelector('i').textContent])));
  check(filters.dups === 4 && filters.older === 1 && filters.signer === 2 && filters.broken === 1, `duplicates ${filters.dups}, older ${filters.older}, other signer ${filters.signer}, unreadable ${filters.broken}`);

  await pg.click('#grid .tile:has-text("خزنتي") >> nth=0');
  await pg.waitForSelector('#panel .p-head h2');
  check((await pg.textContent('#panel')).includes('com.nabil.khazneti'), 'details panel shows the package');
  check(await pg.$$eval('#panel .perms li.s3', (l) => l.length) >= 1, 'sensitive permissions are marked');
  check((await pg.textContent('#panel')).includes('التوقيع يختلف'), 'different signer is explained');

  await pg.click('#grid .tile:has-text("مصروفاتي") >> nth=0');
  await pg.waitForFunction(() => document.querySelector('#panel h2')?.textContent === 'مصروفاتي');
  if (SHOTS) { await pg.waitForTimeout(400); await pg.screenshot({ path: join(SHOTS, 'main-ar.png') }); }

  await pg.click('#filters [data-f="older"]');
  check(await pg.$$eval('#grid .tile', (t) => t.length) === 1, 'filter "older versions" shows one file');
  await pg.click('#filters [data-f="all"]');

  await pg.fill('#q', 'radar');
  check(await pg.$$eval('#grid .tile', (t) => t.length) === 1, 'search by name finds the app');
  await pg.fill('#q', '');
  await pg.dispatchEvent('#q', 'input');

  // rename dialog
  await pg.click('#btnRename');
  await pg.waitForSelector('#renPv li');
  check(/_v\d+\.\d+\.\d+\.(apk|xapk|apks)/.test(await pg.textContent('#renPv')), 'rename preview uses the pattern');
  await pg.click('#mBtns .btn.primary');
  await pg.waitForFunction(() => !document.querySelector('.busy'));
  const renamed = await pg.evaluate(() => window.__calls.filter((c) => c[0] === 'rename_file').length);
  check(renamed >= 9, `rename called for ${renamed} files`);
  check((await pg.textContent('#panel')).includes('_v2.4.0.apk'), 'details show the new file name after renaming');
  await pg.evaluate(() => document.querySelectorAll('.toast').forEach((t) => t.remove()));

  // export dialog
  await pg.click('#btnExport');
  await pg.waitForSelector('#expSize .chip.on');
  if (SHOTS) { await pg.waitForTimeout(400); await pg.screenshot({ path: join(SHOTS, 'export-ar.png') }); }
  await pg.click('#mBtns .btn.primary');
  await pg.waitForFunction(() => window.__calls.some((c) => c[0] === 'export_icons'));
  check(true, 'export icons runs');

  // list view
  await pg.click('#viewSeg [data-view="list"]');
  check(await pg.$$eval('#grid .row-it', (r) => r.length) === demo.items.length, 'list view shows every file');
  if (SHOTS) await pg.screenshot({ path: join(SHOTS, 'list-ar.png') });
  await pg.click('#viewSeg [data-view="grid"]');

  // context menu
  await pg.click('#grid .tile >> nth=2', { button: 'right' });
  check(await pg.isVisible('#ctx'), 'right-click menu opens');
  await pg.keyboard.press('Escape');

  // settings
  await pg.keyboard.press('Control+Comma');
  await pg.waitForSelector('.sets');
  const about = await pg.textContent('.sets');
  check(about.includes('napbeatz@outlook.com') && !/نبيل|Nabil/i.test(about), 'about shows the contact email and no personal name');
  check((await pg.textContent('#lastPath')).includes(demo.folder), 'settings show the remembered folder');
  await pg.keyboard.press('Escape');

  const ids = await pg.$$eval('[id]', (els) => els.map((e) => e.id));
  check(new Set(ids).size === ids.length, 'element ids are unique');
  check(!errors.length, errors.length ? `console errors: ${errors.join(' | ')}` : 'no console errors');
  await ctx.close();
}

// ---------------- English, light
{
  const { pg, errors, ctx } = await page('en', 'light');
  check(await pg.evaluate(() => document.documentElement.dir) === 'ltr', 'English interface is left-to-right');
  await pg.click('#btnFolder');
  await pg.waitForFunction((n) => document.querySelectorAll('#grid .tile').length === n && !document.querySelector('#grid .sk'), demo.items.length);
  await pg.click('#grid .tile:has-text("Khazneti") >> nth=0');
  await pg.waitForSelector('#panel .p-head h2');
  check((await pg.textContent('#panel h2')) === 'Khazneti', 'English app name in English interface');
  if (SHOTS) { await pg.waitForTimeout(400); await pg.screenshot({ path: join(SHOTS, 'main-en.png') }); }
  // App names are data (an Arabic name may show under the English one); everything else must be English.
  const texts = await pg.evaluate(() => { const c = document.body.cloneNode(true); c.querySelectorAll('#grid,.p-head small').forEach((e) => e.remove()); return c.innerText; });
  const arabic = texts.match(/[\u0600-\u06FF][\u0600-\u06FF\s]*/g);
  check(!arabic, arabic ? `Arabic text left in the English interface: ${arabic.join(', ')}` : 'no Arabic text left in the English interface');
  check(!errors.length, errors.length ? `console errors: ${errors.join(' | ')}` : 'no console errors');
  await ctx.close();
}

// ---------------- slow folder: the search is visible, and files show up before it ends
{
  const { pg, errors, ctx } = await page('ar');
  await pg.evaluate(() => { window.__scan = (a) => new Promise((r) => { window.__args = a; window.__end = r; }); });
  await pg.click('#btnFolder');
  await pg.waitForSelector('#scan', { state: 'visible' });
  check(await pg.isHidden('#home') && await pg.isHidden('#none'), 'slow folder: a search message shows instead of an empty folder');
  if (SHOTS_TMP) { await pg.waitForTimeout(500); await pg.screenshot({ path: join(SHOTS_TMP, 'scan.png') }); }
  await pg.evaluate((files) => window.__on['scan-found']({ payload: { scan: window.__args.scan, files } }), demo.items.slice(0, 3).map((i) => i.path));
  await pg.waitForFunction(() => document.querySelectorAll('#grid .tile').length === 3 && !document.querySelector('#grid .sk'));
  check(await pg.isHidden('#scan') && await pg.isVisible('#progress'), 'files found so far are read while the search goes on');
  await pg.evaluate(() => window.__end());
  await pg.waitForFunction((n) => document.querySelectorAll('#grid .tile').length === n && !document.querySelector('#grid .sk'), demo.items.length);
  check(await pg.isHidden('#progress'), 'search ends with every file listed once');
  const order = () => pg.$$eval('#grid .tile', (t) => t.map((x) => x.dataset.id));
  const byName = await order();
  await pg.selectOption('#sort', 'size');
  const bySize = await order();
  await pg.selectOption('#sort', 'name');
  check(byName.join() !== bySize.join() && byName.join() === (await order()).join(), 'sorting reorders the cards');

  // closing during a search stops it and goes home
  await pg.click('#btnFolder');
  await pg.waitForSelector('#scan', { state: 'visible' });
  await pg.click('#btnClear');
  await pg.evaluate(() => window.__end());
  await pg.waitForTimeout(100);
  check(await pg.isVisible('#home') && await pg.isHidden('#gallery'), 'closing during a search returns home');
  check(!errors.length, errors.length ? `console errors: ${errors.join(' | ')}` : 'no console errors');
  await ctx.close();
}

// ---------------- last folder
{
  const { pg, errors, ctx } = await page('ar');
  const full = () => pg.waitForFunction((n) => document.querySelectorAll('#grid .tile').length === n && !document.querySelector('#grid .sk'), demo.items.length);
  check(await pg.isVisible('#home'), 'first start shows the home screen');
  await pg.click('#btnFolder');
  await full();
  await pg.reload();
  await full();
  check(true, 'next start opens the last folder');
  await pg.keyboard.press('Control+Comma');
  if (SHOTS_TMP) { await pg.waitForTimeout(400); await pg.screenshot({ path: join(SHOTS_TMP, 'settings.png') }); }
  await pg.click('[data-opt="last"][data-v="off"]');
  await pg.reload();
  await pg.waitForTimeout(300);
  check(await pg.isVisible('#home'), 'turned off in settings: starts on the home screen');
  await pg.click('#btnFolder');
  await full();
  check(await pg.evaluate(() => JSON.parse(localStorage.getItem('ap.lastFolder'))) === null, 'turned off: the folder is not saved');
  await pg.evaluate(() => { localStorage.setItem('ap.last', '"on"'); localStorage.setItem('ap.lastFolder', '"X:\\\\gone"'); });
  await pg.addInitScript(() => { window.__missing = true; });
  await pg.reload();
  await pg.waitForTimeout(300);
  check(await pg.isVisible('#home') && !(await pg.$('.toast')), 'last folder no longer exists: starts on the home screen');
  await pg.click('#btnFolder');
  await pg.waitForSelector('.toast.error');
  check(await pg.isVisible('#home'), 'opening a missing folder explains why');
  check(!errors.length, errors.length ? `console errors: ${errors.join(' | ')}` : 'no console errors');
  await ctx.close();
}

// ---------------- narrow window: nothing spills out
{
  const { pg, ctx } = await page('ar');
  await pg.setViewportSize({ width: 780, height: 600 });
  await pg.click('#btnFolder');
  await pg.waitForFunction(() => document.querySelectorAll('#grid .tile').length > 5);
  const spill = await pg.evaluate(() => [...document.querySelectorAll('.tile,.top,.bar')].some((e) => e.scrollWidth > e.clientWidth + 2));
  check(!spill, 'small window: cards and bars keep their content inside');
  await ctx.close();
}

await browser.close();
server.close();
if (failures) { console.error(`\n✗ ${failures} check(s) failed`); process.exit(1); }
console.log('\n✓ all interface checks passed');
