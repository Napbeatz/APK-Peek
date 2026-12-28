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
          case 'launch_items': return (window.__launch || []).splice(0);
          case 'rename_back': return null;
          case 'recycle': return !(window.__nas && args.path.includes(window.__nas));
          case 'check_update': if (window.__upd === 'fail') throw 'x'; return window.__upd || null;
          case 'export_icon': if (window.__exp) await new Promise((r) => setTimeout(r, window.__exp)); return null;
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
  check(filters.dups === 2 && filters.older === 1 && filters.signer === 2 && filters.broken === 1, `duplicates ${filters.dups}, older ${filters.older}, other signer ${filters.signer}, unreadable ${filters.broken}`);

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

  // rename dialog: with nothing selected it is for every app shown
  await pg.keyboard.press('Escape'); await pg.click('#grid .tile:has-text("مصروفاتي") >> nth=0');
  await pg.keyboard.press('F2'); await pg.waitForSelector('#renPv li');
  check(await pg.$$eval('#renPv li', (l) => l.length) === 1 && (await pg.textContent('#btnRename')).includes('(1)'), 'one app selected: only that one is renamed');
  await pg.keyboard.press('Escape'); await pg.click('#grid .tile.on', { modifiers: ['Control'] });
  check((await pg.textContent('#btnRename')).includes('الكل'), 'nothing selected: the button says it is for all');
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
  await pg.waitForFunction(() => window.__calls.some((c) => c[0] === 'export_icon'));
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

// ---------------- opening more files, search, undo, cleaning up, updates
{
  const { pg, errors, ctx } = await page('ar');
  const tiles = () => pg.$$eval('#grid .tile b', (b) => b.map((x) => x.textContent));
  const calls = (n) => pg.evaluate((n) => window.__calls.filter((c) => c[0] === n).map((c) => c[1]), n);
  const N = demo.items.length, noToasts = () => pg.evaluate(() => document.querySelectorAll('.toast').forEach((t) => t.remove()));
  const full = () => pg.waitForFunction((n) => document.querySelectorAll('#grid .tile').length === n && !document.querySelector('#grid .sk'), N);
  await pg.evaluate((p) => { window.__launch = p; p.forEach(() => window.__on['open-items']({})); }, demo.items.slice(0, 3).map((i) => i.path));
  await pg.waitForFunction(() => document.querySelectorAll('#grid .tile').length === 3 && !document.querySelector('#grid .sk'));
  check((await pg.textContent('#srcName')) === '3 ملفات', 'files opened together from Explorer all show');
  await pg.click('#btnFolder'); await full();
  await pg.evaluate((p) => { window.__launch = [p]; window.__on['open-items']({}); }, demo.items[2].path);
  await pg.waitForSelector('#panel h2'); check((await tiles()).length === N && (await pg.textContent('#panel h2')) === 'روابطي', 'a file opened from Explorer keeps the folder, and shows its details');

  for (const [q, n] of [['مصروفاتى', 2], ['radar رادار', 1], ['٢.٤', 1], ['سجلاتى', 1]]) { await pg.fill('#q', q); check((await tiles()).length === n, `search: ${q}`); }
  await pg.fill('#q', ''); await pg.keyboard.press('Escape'); await pg.keyboard.press('Escape');
  await pg.click('#grid .tile >> nth=0'); await pg.click('#grid .tile >> nth=1', { modifiers: ['Control'] });
  check((await pg.textContent('#btnExport')).includes('(2)'), 'the button counts the selection');
  await pg.fill('#q', 'radar'); check(!(await pg.textContent('#btnExport')).includes('2'), 'what a search hides is not selected any more');
  await pg.fill('#q', ''); const n1 = (await calls('list_packages')).length; await pg.locator('#q').blur(); await pg.keyboard.press('F5'); await full();
  check((await calls('list_packages')).length === n1 + 1, 'F5 reads the folder again');

  await pg.click('#grid .tile >> nth=0'); await pg.keyboard.press('Delete'); check((await tiles()).length === N - 1 && (await pg.textContent('.toast')).includes('باقية'), 'removing from the list says the file stays');
  await pg.click('.toast button'); check((await tiles()).length === N, 'and can be undone'); await noToasts();

  await pg.click('#grid .tile:has-text("رادار")'); await pg.click('#btnRename'); await pg.fill('#renPat', '{name} X');
  const b = await pg.locator('#renPat').boundingBox(); await pg.mouse.move(b.x + 40, b.y + 10); await pg.mouse.down(); await pg.mouse.move(8, 500); await pg.mouse.up();
  check(await pg.isVisible('#modal'), 'selecting text past the edge does not close the window');
  await pg.mouse.click(8, 500); await pg.click('#btnRename'); check(await pg.inputValue('#renPat') === '{name} X', 'the name pattern is kept when the window closes');
  await pg.keyboard.press('Enter'); await pg.waitForSelector('.toast.success'); check((await pg.textContent('#panel')).includes('رادار X.apk') || (await pg.textContent('#panel')).includes('Radar X.apk'), 'Enter renames');
  await pg.keyboard.press('Control+z'); await pg.waitForFunction(() => window.__calls.some((c) => c[0] === 'rename_back')); check((await calls('rename_back'))[0].old.endsWith('radar.apk') && (await pg.textContent('#panel')).includes('radar.apk'), 'Ctrl+Z gives the old name back'); await noToasts();

  check((await pg.textContent('#btnClean i')) === '1', 'only a copy with a better one from the same signer can be cleaned up');
  await pg.click('#btnClean'); await pg.waitForSelector('#cleanList li'); if (SHOTS) { await pg.waitForTimeout(300); await pg.screenshot({ path: join(SHOTS, 'clean-ar.png') }); }
  await pg.uncheck('#cleanList input'); check(await pg.isDisabled('#cleanGo'), 'nothing left to move: the button is off'); await pg.check('#cleanList input');
  await pg.evaluate(() => { window.__nas = 'masrufati-old'; }); await pg.click('#cleanGo'); await pg.waitForFunction(() => document.querySelector('#mBody').textContent.includes('الشبكة')); check((await tiles()).length === N, 'no Recycle Bin: the file stays, and says why'); await pg.click('#mBtns .primary');
  await pg.evaluate(() => { window.__nas = null; }); await pg.click('#btnClean'); await pg.click('#cleanGo'); await pg.waitForSelector('.toast.success');
  const gone = (await calls('recycle')).at(-1); check((await tiles()).length === N - 1 && gone.path.endsWith('masrufati-old.apk') && gone.keep.endsWith('Masrufati_2.4.0.apk') && await pg.isHidden('#btnClean'), 'the older copy goes, the newest stays'); await noToasts();

  const g = await pg.evaluate(() => { const mk = (o) => ({ id: nextId++, state: 'ok', package: 'p', kind: 'apk', versionCode: 5, modified: 1, abis: [], signer: { sha256: 'A' }, permissions: [], splits: [], file: 'f', path: 'f', ...o });
    const run = (...l) => { const k = st.items; st.items = l; analyze(); const r = l.map((i) => (i.dup ? 'd' : '') + (i.older ? 'o' : '') + (i.otherCpu ? 'c' : '') + (i.better ? 'b' : '')).join(); st.items = k; analyze(); return r; };
    return [run(mk({ abis: ['arm64-v8a'] }), mk({ abis: ['x86'] })), run(mk({ versionCode: 4, abis: ['x86'] }), mk({ abis: ['arm64-v8a'] })), run(mk({ versionCode: 4 }), mk({ signer: { sha256: 'B' } })), run(mk({ versionCode: 4, kind: 'xapk' }), mk({})), run(mk({}), mk({ modified: 2 }), mk({ versionCode: 3 }))]; });
  check(g.join(' ') === 'c,c , o, o, db,d,ob', `same version for another CPU is not a duplicate; other signers and formats are never cleaned: ${g.join(' ')}`);

  await pg.evaluate(() => { window.__exp = 60; }); await pg.keyboard.press('Escape'); await pg.keyboard.press('Escape'); await pg.click('#btnExport'); await pg.click('#mBtns .primary'); await pg.click('.busy .btn'); await pg.waitForSelector('.toast');
  check((await pg.textContent('.toast')).includes('توقف') && (await calls('export_icon')).length < N, 'exporting shows progress and can be stopped'); await noToasts();

  const upd = async () => { await pg.click('#btnSettings'); await pg.click('#setUpd'); await pg.waitForFunction(() => !document.querySelector('.busy') && !document.querySelector('#modal').hidden && !document.querySelector('.sets')); };
  await upd(); check((await pg.textContent('#mTitle')).includes('أحدث'), 'update check: says when there is none'); await pg.click('#mBtns .primary');
  await pg.click('#grid .tile >> nth=0'); await pg.keyboard.press('Escape'); check(await pg.isHidden('#panel'), 'Escape still closes the details afterwards');
  await pg.evaluate(() => { window.__upd = { version: '9.9.9', notes: '# x\n\n## ✨ الجديد\n\n- **ميزة:** وصف <b>\n' }; }); await upd();
  check((await pg.textContent('#mTitle')).includes('9.9.9') && (await pg.textContent('.md li')) === 'ميزة: وصف <b>' && await pg.isVisible('#updBar'), 'a new version opens in a window with what is new');
  if (SHOTS_TMP) { await pg.waitForTimeout(300); await pg.screenshot({ path: join(SHOTS_TMP, 'update.png') }); } await pg.click('#mBtns .ghost');
  const log = await pg.evaluate(() => { logErr('inspect', 'D:\\سري\\خطاب.apk: Access is denied. (os error 5)'); logErr('rename_file', 'failed:87'); logJs(new TypeError('bad "D:/سري" سارة')); return logRead().join('\n'); });
  check(!/سري|سارة|خطاب|D:/.test(log) && log.includes('os error 5') && log.includes('failed:87'), 'the error log has no file names');
  check(!errors.length, errors.join(' | ') || 'no console errors');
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
