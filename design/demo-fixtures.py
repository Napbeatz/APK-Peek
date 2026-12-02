# Builds tests/fixtures/demo.json: made-up packages (with drawn icons) used by the
# interface test and for the README screenshots. Run: python3 design/demo-fixtures.py
import base64, hashlib, json, os, re, cairosvg

ICONS = os.path.join('node_modules', 'lucide-static', 'icons')
def glyph(name):
    s = open(os.path.join(ICONS, name + '.svg')).read()
    return s[s.index('>', s.index('<svg')) + 1:s.rindex('</svg>')]

def icon(g, c1, c2, fg='#ffffff'):
    svg = f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 108 108" width="160" height="160">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{c1}"/><stop offset="1" stop-color="{c2}"/></linearGradient></defs>
<rect x="4" y="4" width="100" height="100" rx="30" fill="url(#g)"/>
<g transform="translate(30 30)" fill="none" stroke="{fg}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><g transform="scale(2)">{glyph(g)}</g></g></svg>'''
    png = cairosvg.svg2png(bytestring=svg.encode(), output_width=160, output_height=160)
    return 'data:image/png;base64,' + base64.b64encode(png).decode()

def sha(seed):
    h = hashlib.sha256(seed.encode()).hexdigest().upper()
    return ':'.join(h[i:i + 2] for i in range(0, 64, 2))

ME = dict(schemes=['v2', 'v3'], sha256=sha('nabil'), subject='CN=Nabil Al-Turki, C=SA', commonName='Nabil Al-Turki',
          organization='', issuer='CN=Nabil Al-Turki, C=SA', validFrom='2026-01-10', validTo='2051-01-04', debug=False)
OTHER = dict(ME, sha256=sha('someone-else'), subject='CN=Unknown, O=Repack', commonName='Unknown', organization='Repack')
DEBUG = dict(ME, schemes=['v1', 'v2'], sha256=sha('debug'), subject='CN=Android Debug, O=Android, C=US', commonName='Android Debug', organization='Android', debug=True)
P = lambda *a: ['android.permission.' + x for x in a]
apps = [
  ('Masrufati_2.4.0.apk', 'مصروفاتي', 'Masrufati', 'com.nabil.masrufati', '2.4.0', 240, 24, 35, 'wallet', '#22c27a', '#0e7a55', P('INTERNET', 'CAMERA', 'POST_NOTIFICATIONS', 'USE_BIOMETRIC'), ME, 'apk', 18.4),
  ('masrufati-old.apk', 'مصروفاتي', 'Masrufati', 'com.nabil.masrufati', '2.3.1', 231, 24, 34, 'wallet', '#22c27a', '#0e7a55', P('INTERNET', 'CAMERA', 'POST_NOTIFICATIONS'), ME, 'apk', 17.9),
  ('rawabti.apk', 'روابطي', 'Rawabti', 'com.nabil.rawabti', '1.8.2', 182, 26, 35, 'link', '#3b82f6', '#1e40af', P('INTERNET', 'ACCESS_NETWORK_STATE'), ME, 'apk', 6.2),
  ('Khazneti_3.1.0.apk', 'خزنتي', 'Khazneti', 'com.nabil.khazneti', '3.1.0', 310, 28, 35, 'lock-keyhole', '#f59e0b', '#b45309', P('INTERNET', 'USE_BIOMETRIC', 'CAMERA', 'READ_MEDIA_IMAGES'), ME, 'apk', 22.7),
  ('khazneti_mod.apk', 'خزنتي', 'Khazneti', 'com.nabil.khazneti', '3.1.0', 310, 28, 35, 'lock-keyhole', '#f59e0b', '#b45309', P('INTERNET', 'USE_BIOMETRIC', 'CAMERA', 'READ_CONTACTS', 'READ_SMS', 'SYSTEM_ALERT_WINDOW'), OTHER, 'apk', 23.1),
  ('sijilaty.xapk', 'سجلاتي', 'Sijilaty', 'com.nabil.sijilaty', '1.5.0', 150, 24, 35, 'clipboard-list', '#8b5cf6', '#5b21b6', P('INTERNET', 'READ_EXTERNAL_STORAGE', 'POST_NOTIFICATIONS'), ME, 'xapk', 41.3),
  ('radar.apk', 'رادار', 'Radar', 'com.nabil.radar', '2.0.1', 201, 26, 35, 'radar', '#ef4444', '#991b1b', P('INTERNET', 'ACCESS_FINE_LOCATION', 'ACCESS_COARSE_LOCATION', 'POST_NOTIFICATIONS', 'FOREGROUND_SERVICE'), ME, 'apk', 12.8),
  ('bayt-alhuruf.apks', 'بيت الحروف', 'Bayt Alhuruf', 'com.nabil.bayt', '1.0.3', 103, 24, 35, 'book-open', '#ec4899', '#9d174d', P('INTERNET', 'RECORD_AUDIO'), ME, 'apks', 64.5),
  ('widgetati-debug.apk', 'ويدجتاتي', 'Widgetati', 'com.nabil.widgetati', '0.9.0', 90, 29, 35, 'layout-dashboard', '#14b8a6', '#0f766e', P('INTERNET', 'READ_CALENDAR', 'ACCESS_COARSE_LOCATION'), DEBUG, 'apk', 9.6),
  ('sayyarati.apk', 'سيارتي', 'Sayyarati', 'com.nabil.sayyarati', '1.2.0', 120, 29, 35, 'car', '#64748b', '#1e293b', P('INTERNET', 'BLUETOOTH_CONNECT', 'QUERY_ALL_PACKAGES', 'SYSTEM_ALERT_WINDOW'), ME, 'apk', 15.1),
  ('tatwirati.apk', 'تطويراتي', 'Tatwirati', 'com.nabil.tatwirati', '1.1.0', 110, 24, 35, 'git-branch', '#06b6d4', '#155e75', P('INTERNET'), ME, 'apk', 4.9),
]
items = []
base = 'D:\\Downloads\\Android\\'
cache = {}
for i, (f, ar, en, pkg, vn, vc, mn, tg, g, c1, c2, perms, signer, kind, mb) in enumerate(apps):
    key = (g, c1)
    if key not in cache:
        cache[key] = icon(g, c1, c2)
    items.append(dict(path=base + f, file=f, modified=1764000000000 - i * 86400000 * 3, icon=cache[key], error=None, kind=kind,
                      fileSize=int(mb * 1048576), package=pkg, label=en, labelAr=ar, labelEn=en, versionName=vn, versionCode=vc,
                      minSdk=mn, targetSdk=tg, permissions=perms, abis=['arm64-v8a', 'armeabi-v7a'] if kind != 'apk' else [],
                      splits=['config.arm64_v8a', 'config.ar', 'config.xxhdpi'] if kind == 'apks' else [], signer=signer))
items.append(dict(path=base + 'old-backup.apk', file='old-backup.apk', modified=1760000000000, icon='', error='invalid', fileSize=2400000))
json.dump({'folder': base.rstrip('\\'), 'items': items}, open('tests/fixtures/demo.json', 'w'), ensure_ascii=False)
print(len(items), 'items')
