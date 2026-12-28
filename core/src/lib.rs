//! APK Peek core: reads Android packages (APK, XAPK, APKS, APKM) without
//! running anything from them, and draws the app icon.
//!
//! Every read is size-capped so a broken or hostile file fails quietly
//! instead of eating memory — this code also runs inside Windows Explorer.

mod arsc;
mod axml;
mod bytes;
mod render;
mod sign;
mod value;

use std::fs::File;
use std::cell::RefCell;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::rc::Rc;

use serde::Serialize;

pub use render::Icon;
pub use sign::Signer;
use value::Value;

/// Largest single entry we decompress (manifest, resource table, image).
const MAX_ENTRY: u64 = 48 * 1024 * 1024;
/// Largest compressed main APK of a bundle we unpack into memory: in the app, and inside Explorer.
const MAX_BASE: u64 = 1536 * 1024 * 1024;
const MAX_BASE_SHELL: u64 = 384 * 1024 * 1024;
/// Memory for all the compressed split APKs of a bundle together.
const MAX_SPLITS: u64 = 128 * 1024 * 1024;

/// Permissions an app asks for on one of its services rather than in the
/// permission list, though they are the most powerful ones.
const SERVICE_PERMISSIONS: [&str; 5] = [
    "android.permission.BIND_ACCESSIBILITY_SERVICE",
    "android.permission.BIND_NOTIFICATION_LISTENER_SERVICE",
    "android.permission.BIND_DEVICE_ADMIN",
    "android.permission.BIND_VPN_SERVICE",
    "android.permission.BIND_INPUT_METHOD",
];

pub trait Source: Read + Seek {}
impl<T: Read + Seek> Source for T {}

type Zip = zip::ZipArchive<Box<dyn Source>>;

#[derive(Debug)]
pub enum Error {
    NotAPackage,
    Io(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotAPackage => write!(f, "not an Android package"),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Apk,
    Xapk,
    Apks,
    Apkm,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub kind: Option<Kind>,
    pub file_size: u64,
    pub package: String,
    pub label: String,
    pub label_ar: String,
    pub label_en: String,
    pub version_name: String,
    pub version_code: i64,
    pub min_sdk: i64,
    pub target_sdk: i64,
    pub permissions: Vec<String>,
    pub abis: Vec<String>,
    pub splits: Vec<String>,
    pub signer: Option<Signer>,
}

struct Apk {
    zip: Zip,
    table: Option<arsc::Table>,
}

impl Apk {
    fn open(src: Box<dyn Source>) -> Result<Apk, Error> {
        let zip = zip::ZipArchive::new(src).map_err(|_| Error::NotAPackage)?;
        let mut apk = Apk { zip, table: None };
        if let Some(t) = apk.read("resources.arsc") {
            apk.table = arsc::Table::parse(&t);
        }
        Ok(apk)
    }

    fn read(&mut self, name: &str) -> Option<Vec<u8>> {
        read_entry(&mut self.zip, name, MAX_ENTRY)
    }

    fn has(&self, name: &str) -> bool {
        self.zip.index_for_name(name).is_some()
    }

    fn names(&self) -> Vec<String> {
        zip_names(&self.zip)
    }
}

fn zip_names<R: Read + Seek>(z: &zip::ZipArchive<R>) -> Vec<String> {
    z.file_names().filter_map(|n| n.ok().map(|c| c.into_owned())).collect()
}

fn read_entry<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str, max: u64) -> Option<Vec<u8>> {
    let f = zip.by_name(name).ok()?;
    if f.size() > max {
        return None;
    }
    let mut out = Vec::with_capacity(f.size() as usize);
    f.take(max + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= max).then_some(out)
}

/// One open file read from several places, each with its own position. A bundle
/// and the APKs stored in it share the same file this way, so nothing is copied.
#[derive(Clone)]
struct Shared {
    file: Rc<RefCell<Box<dyn Source>>>,
    start: u64,
    len: u64,
    pos: u64,
}

impl Shared {
    fn new(mut src: Box<dyn Source>) -> std::io::Result<Shared> {
        let len = src.seek(SeekFrom::End(0))?;
        Ok(Shared { file: Rc::new(RefCell::new(src)), start: 0, len, pos: 0 })
    }
    /// A byte range of the file, read as if it were a whole file.
    fn part(&self, start: u64, len: u64) -> Shared {
        Shared { file: self.file.clone(), start, len, pos: 0 }
    }
    fn boxed(&self) -> Box<dyn Source> {
        Box::new(BufReader::with_capacity(64 * 1024, Shared { pos: 0, ..self.clone() }))
    }
}

/// An uncompressed entry of a bundle, read in place.
fn stored_entry<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str, whole: &Shared) -> Option<Shared> {
    let f = zip.by_name(name).ok()?;
    if f.compression() != zip::CompressionMethod::Stored || f.encrypted() || f.compressed_size() != f.size() {
        return None;
    }
    Some(whole.part(f.data_start()?, f.size()))
}

impl Read for Shared {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = (buf.len() as u64).min(self.len.saturating_sub(self.pos)) as usize;
        if n == 0 {
            return Ok(0);
        }
        let at = self.start.checked_add(self.pos).ok_or(std::io::ErrorKind::InvalidInput)?;
        let mut file = self.file.borrow_mut();
        file.seek(SeekFrom::Start(at))?;
        let n = file.read(&mut buf[..n])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for Shared {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        let to = match pos {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(d) => self.len.checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        self.pos = to.ok_or(std::io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}

/// The APKs of a bundle: at the top, or (Google's bundletool) under `splits/`,
/// or one complete APK per device under `standalones/`.
fn bundle_apks(names: &[String]) -> Vec<&String> {
    let apk = |n: &&String| n.to_ascii_lowercase().ends_with(".apk");
    let top: Vec<&String> = names.iter().filter(apk).filter(|n| !n.contains('/')).collect();
    if !top.is_empty() {
        return top;
    }
    let splits: Vec<&String> = names.iter().filter(apk).filter(|n| n.starts_with("splits/")).collect();
    if !splits.is_empty() {
        return splits;
    }
    names.iter().filter(apk).filter(|n| n.starts_with("standalones/")).take(1).collect()
}

/// `splits/base-arm64_v8a.apk` → `base-arm64_v8a`
fn split_name(entry: &str) -> String {
    let n = entry.rsplit('/').next().unwrap_or(entry);
    n.get(..n.len().saturating_sub(4)).unwrap_or(n).to_string()
}

/// The CPU a split is for, from its name.
fn split_abi(name: &str) -> Option<&'static str> {
    [("arm64_v8a", "arm64-v8a"), ("armeabi_v7a", "armeabi-v7a"), ("x86_64", "x86_64"), ("x86", "x86"), ("armeabi", "armeabi")].into_iter().find(|(k, _)| name.replace('-', "_").contains(k)).map(|(_, v)| v)
}

pub struct Package {
    kind: Kind,
    base: Apk,
    splits: Vec<(String, Apk)>,
    /// Splits too big to unpack: only their names are known.
    unread: Vec<String>,
    manifest: axml::Element,
    /// icon.png that bundle formats keep next to the APKs.
    bundle_icon: Option<Vec<u8>>,
    bundle_meta: Option<serde_json_lite::Meta>,
    file_size: u64,
    signer: Option<Signer>,
}

impl Package {
    pub fn open_path(path: &Path) -> Result<Package, Error> {
        let f = File::open(path)?;
        let size = f.metadata().map(|m| m.len()).unwrap_or(0);
        Package::open_with(Box::new(f), size, MAX_BASE)
    }

    /// From a stream, as Explorer gives files.
    pub fn open(src: Box<dyn Source>, file_size: u64) -> Result<Package, Error> {
        Package::open_with(src, file_size, MAX_BASE_SHELL)
    }

    /// From a file inside Explorer, which must stay small.
    pub fn open_path_small(path: &Path) -> Result<Package, Error> {
        let f = File::open(path)?;
        let size = f.metadata().map(|m| m.len()).unwrap_or(0);
        Package::open_with(Box::new(f), size, MAX_BASE_SHELL)
    }

    fn open_with(src: Box<dyn Source>, file_size: u64, max_base: u64) -> Result<Package, Error> {
        let whole = Shared::new(src)?;
        let mut outer = zip::ZipArchive::new(whole.boxed()).map_err(|_| Error::NotAPackage)?;
        if outer.index_for_name("AndroidManifest.xml").is_some() {
            let signer = signer_of(&mut whole.boxed());
            let mut base = Apk::open(whole.boxed())?;
            let manifest = base.read("AndroidManifest.xml").and_then(|m| axml::parse(&m)).ok_or(Error::NotAPackage)?;
            return Ok(Package { kind: Kind::Apk, base, splits: vec![], unread: vec![], manifest, bundle_icon: None, bundle_meta: None, file_size, signer });
        }

        // A bundle: a zip that holds the base APK and its split APKs.
        let names: Vec<String> = zip_names(&outer);
        let apks = bundle_apks(&names);
        if apks.is_empty() {
            return Err(Error::NotAPackage);
        }
        let meta = ["manifest.json", "info.json", "meta.sai_v2.json", "meta.sai_v1.json"]
            .iter()
            .find_map(|n| read_entry(&mut outer, n, 4 * 1024 * 1024))
            .map(|b| serde_json_lite::parse(&b));
        let kind = if names.iter().any(|n| n == "manifest.json") {
            Kind::Xapk
        } else if names.iter().any(|n| n == "info.json") {
            Kind::Apkm
        } else {
            Kind::Apks
        };
        let bundle_icon = ["icon.png", "icon.webp", "icon.jpg"].iter().find_map(|n| read_entry(&mut outer, n, 8 * 1024 * 1024));

        let mut base_name: Option<String> = apks.iter().find(|n| n.eq_ignore_ascii_case("base.apk") || n.ends_with("/base-master.apk")).map(|s| s.to_string());
        if base_name.is_none() {
            if let Some(pkg) = meta.as_ref().map(|m| m.package.clone()).filter(|p| !p.is_empty()) {
                base_name = apks.iter().find(|n| n.trim_end_matches(".apk") == pkg).map(|s| s.to_string());
            }
        }
        let mut base: Option<(Apk, axml::Element, Option<Signer>)> = None;
        let mut splits = Vec::new();
        let (mut unread, mut room) = (Vec::new(), MAX_SPLITS);
        // Base first (by name), otherwise the first APK whose manifest is not a split.
        let mut order: Vec<String> = apks.iter().map(|s| s.to_string()).collect();
        if let Some(b) = &base_name {
            order.retain(|n| n != b);
            order.insert(0, b.clone());
        }
        for name in order {
            let mut cur: Box<dyn Source> = match stored_entry(&mut outer, &name, &whole) {
                Some(part) => part.boxed(),
                None => {
                    // The main APK is always first; the splits share what is left.
                    let max = if base.is_none() { max_base } else { room };
                    match read_entry(&mut outer, &name, max) {
                        Some(bytes) => {
                            if base.is_some() {
                                room -= bytes.len() as u64;
                            }
                            Box::new(Cursor::new(bytes))
                        }
                        None => {
                            unread.push(split_name(&name));
                            continue;
                        }
                    }
                }
            };
            let signer = if base.is_none() { signer_of(&mut cur) } else { None };
            let _ = cur.seek(SeekFrom::Start(0));
            let Ok(mut apk) = Apk::open(cur) else { continue };
            let man = apk.read("AndroidManifest.xml").and_then(|m| axml::parse(&m));
            let is_split = man.as_ref().map(|m| m.attr(0, "split").is_some()).unwrap_or(true);
            match (&base, man) {
                (None, Some(m)) if !is_split || base_name.as_deref() == Some(name.as_str()) => base = Some((apk, m, signer)),
                _ => splits.push((split_name(&name), apk)),
            }
        }
        let (base, manifest, signer) = base.ok_or(Error::NotAPackage)?;
        Ok(Package { kind, base, splits, unread, manifest, bundle_icon, bundle_meta: meta, file_size, signer })
    }

    fn app(&self) -> Option<&axml::Element> {
        self.manifest.child("application")
    }

    fn table(&self) -> Option<&arsc::Table> {
        self.base.table.as_ref()
    }

    fn text(&self, v: Option<&Value>, lang: &str) -> String {
        match v {
            Some(Value::Str(s)) => s.clone(),
            Some(r @ Value::Ref(_)) => match self.table().map(|t| t.resolve(r, lang)) {
                Some(Value::Str(s)) => s,
                _ => String::new(),
            },
            Some(Value::Int(i)) => i.to_string(),
            _ => String::new(),
        }
    }

    pub fn info(&self) -> Info {
        let m = &self.manifest;
        let label_v = self.app().and_then(|a| a.attr(0x0101_0001, "label")).cloned();
        let label_id = match label_v {
            Some(Value::Ref(id)) => id,
            _ => 0,
        };
        let has = |lang: &str| self.table().map(|t| t.has_language(label_id, lang)).unwrap_or(false);
        let mut label = self.text(label_v.as_ref(), "");
        let label_ar = if has("ar") { self.text(label_v.as_ref(), "ar") } else { String::new() };
        let mut label_en = if has("en") { self.text(label_v.as_ref(), "en") } else { String::new() };
        let meta = self.bundle_meta.clone().unwrap_or_default();
        if label.is_empty() {
            label = meta.name.clone();
        }
        if label_en.is_empty() {
            label_en = label.clone();
        }
        let sdk = m.child("uses-sdk");
        let mut permissions: Vec<String> = m
            .children
            .iter()
            .filter(|c| c.name.starts_with("uses-permission"))
            .filter_map(|c| c.attr(0x0101_0003, "name").and_then(|v| v.as_str()).map(String::from))
            .collect();
        let mut all = Vec::new();
        m.walk(&mut all);
        for e in all.iter().filter(|e| e.name == "service" || e.name == "receiver") {
            if let Some(p) = e.attr(0x0101_0006, "permission").and_then(|v| v.as_str()).filter(|p| SERVICE_PERMISSIONS.contains(p)) {
                permissions.push(p.to_string());
            }
        }
        permissions.sort();
        permissions.dedup();

        let mut abis: Vec<String> = Vec::new();
        let mut add_abis = |names: Vec<String>| {
            for n in names {
                if let Some(rest) = n.strip_prefix("lib/") {
                    if let Some(abi) = rest.split('/').next() {
                        if !abi.is_empty() && !abis.iter().any(|a| a == abi) {
                            abis.push(abi.to_string());
                        }
                    }
                }
            }
        };
        add_abis(self.base.names());
        for (_, s) in &self.splits {
            add_abis(s.names());
        }
        for abi in self.unread.iter().filter_map(|n| split_abi(n)) {
            if !abis.iter().any(|a| a == abi) {
                abis.push(abi.to_string());
            }
        }
        abis.sort();

        let mut package = m.attr(0, "package").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        if package.is_empty() {
            package = meta.package.clone();
        }
        let mut version_name = self.text(m.attr(0x0101_021c, "versionName"), "");
        if version_name.is_empty() {
            version_name = meta.version_name.clone();
        }
        Info {
            kind: Some(self.kind),
            file_size: self.file_size,
            package,
            label,
            label_ar,
            label_en,
            version_name,
            version_code: m.attr(0x0101_021b, "versionCode").and_then(|v| v.as_i64()).unwrap_or(meta.version_code),
            min_sdk: sdk.and_then(|s| s.attr(0x0101_020c, "minSdkVersion")).and_then(|v| v.as_i64()).unwrap_or(1),
            target_sdk: sdk.and_then(|s| s.attr(0x0101_0270, "targetSdkVersion")).and_then(|v| v.as_i64()).unwrap_or(0),
            permissions,
            abis,
            splits: self.splits.iter().map(|(n, _)| n).chain(&self.unread).cloned().collect(),
            signer: self.signer.clone(),
        }
    }

    /// The app icon as a square image of `size` pixels.
    pub fn icon(&mut self, size: u32) -> Option<Icon> {
        self.icon_with(size, false)
    }

    /// Test hook: draw the XML (adaptive/vector) icon even when a bitmap exists.
    #[doc(hidden)]
    pub fn icon_with(&mut self, size: u32, prefer_xml: bool) -> Option<Icon> {
        let size = size.clamp(16, 1024);
        let id = self.app().and_then(|a| match a.attr(0x0101_0002, "icon").or_else(|| a.attr(0x0101_052c, "roundIcon")) {
            Some(Value::Ref(id)) => Some(*id),
            _ => None,
        });
        // Some apps only set the icon on the launcher activity.
        let id = id.or_else(|| {
            let mut all = Vec::new();
            self.manifest.walk(&mut all);
            all.iter().find_map(|e| match e.attr(0x0101_0002, "icon") {
                Some(Value::Ref(id)) if e.name == "activity" || e.name == "activity-alias" => Some(*id),
                _ => None,
            })
        });
        if let Some(id) = id {
            let table = self.base.table.take();
            let out = table.as_ref().and_then(|t| render::icon(t, &mut |p: &str| self.file(p), id, size, prefer_xml));
            self.base.table = table;
            if out.is_some() {
                return out;
            }
        }
        self.bundle_icon.as_deref().and_then(|b| render::from_image_bytes(b, size))
    }

    /// A file from the base APK, or from a split (density splits hold the images).
    fn file(&mut self, path: &str) -> Option<Vec<u8>> {
        if self.base.has(path) {
            return self.base.read(path);
        }
        self.splits.iter_mut().find(|(_, s)| s.has(path)).and_then(|(_, s)| s.read(path))
    }
}

/// Reads the v2/v3 signing block, then falls back to the v1 JAR signature.
fn signer_of(src: &mut Box<dyn Source>) -> Option<Signer> {
    let len = src.seek(SeekFrom::End(0)).ok()?;
    let tail_len = len.min(65_557 + 22);
    src.seek(SeekFrom::Start(len - tail_len)).ok()?;
    let mut tail = vec![0u8; tail_len as usize];
    src.read_exact(&mut tail).ok()?;
    let eocd = (0..tail.len().saturating_sub(21)).rev().find(|&i| tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])?;
    let cd = u32::from_le_bytes(tail[eocd + 16..eocd + 20].try_into().ok()?) as u64;
    let mut schemes = Vec::new();
    let mut cert: Option<Vec<u8>> = None;
    if cd >= 32 {
        src.seek(SeekFrom::Start(cd - 24)).ok()?;
        let mut foot = [0u8; 24];
        if src.read_exact(&mut foot).is_ok() && &foot[8..] == b"APK Sig Block 42" {
            let size = u64::from_le_bytes(foot[..8].try_into().ok()?);
            if size <= 32 * 1024 * 1024 && size + 8 <= cd {
                src.seek(SeekFrom::Start(cd - size - 8)).ok()?;
                let mut block = vec![0u8; (size + 8) as usize];
                if src.read_exact(&mut block).is_ok() {
                    for (id, v) in sign::block_pairs(&block) {
                        let s = match id {
                            0x7109_871a => "v2",
                            0xf053_68c0 => "v3",
                            0x1b93_ad61 => "v3.1",
                            _ => continue,
                        };
                        schemes.push(s.to_string());
                        if cert.is_none() {
                            cert = sign::scheme_cert(v).map(|c| c.to_vec());
                        }
                    }
                }
            }
        }
    }
    // v1 (JAR signing) certificate.
    let _ = src.seek(SeekFrom::Start(0));
    let mut v1: Option<Vec<u8>> = None;
    {
        let mut tmp = Reopen::new(src).ok()?;
        if let Ok(mut z) = zip::ZipArchive::new(&mut tmp) {
            let name = zip_names(&z).into_iter().find(|n| {
                let u = n.to_ascii_uppercase();
                u.starts_with("META-INF/") && (u.ends_with(".RSA") || u.ends_with(".DSA") || u.ends_with(".EC"))
            });
            if let Some(n) = name {
                if let Ok(f) = z.by_name(&n) {
                    let mut b = Vec::new();
                    if f.take(1024 * 1024).read_to_end(&mut b).is_ok() {
                        v1 = sign::pkcs7_cert(&b).map(|c| c.to_vec());
                    }
                }
            }
        }
    }
    if v1.is_some() {
        schemes.insert(0, "v1".into());
    }
    // Signed, even when the certificate itself cannot be read.
    match cert.or(v1).and_then(|der| sign::from_cert(&der, schemes.clone())) {
        Some(s) => Some(s),
        None if !schemes.is_empty() => Some(Signer { schemes, ..Default::default() }),
        None => None,
    }
}

/// Borrows a source so a temporary zip reader can use it without taking ownership.
struct Reopen<'a> {
    inner: &'a mut Box<dyn Source>,
}

impl<'a> Reopen<'a> {
    fn new(inner: &'a mut Box<dyn Source>) -> std::io::Result<Self> {
        inner.seek(SeekFrom::Start(0))?;
        Ok(Self { inner })
    }
}

impl Read for Reopen<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf)
    }
}

impl Seek for Reopen<'_> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}

/// The few fields we need from a bundle's JSON metadata, without a JSON dependency.
mod serde_json_lite {
    #[derive(Debug, Clone, Default)]
    pub struct Meta {
        pub package: String,
        pub name: String,
        pub version_name: String,
        pub version_code: i64,
    }

    pub fn parse(b: &[u8]) -> Meta {
        let s = String::from_utf8_lossy(b);
        let field = |keys: &[&str]| -> String {
            for k in keys {
                let pat = format!("\"{k}\"");
                if let Some(i) = s.find(&pat) {
                    let rest = s[i + pat.len()..].trim_start().trim_start_matches(':').trim_start();
                    if let Some(r) = rest.strip_prefix('"') {
                        if let Some(end) = r.find('"') {
                            return r[..end].to_string();
                        }
                    } else {
                        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
                        return rest[..end].to_string();
                    }
                }
            }
            String::new()
        };
        Meta {
            package: field(&["package_name", "pname", "package"]),
            name: field(&["name", "app_name", "label"]),
            version_name: field(&["version_name", "release_version", "versionName"]),
            version_code: field(&["version_code", "versioncode", "versionCode"]).parse().unwrap_or(0),
        }
    }
}

/// Debug helper: compiled XML as indented text.
#[doc(hidden)]
pub fn debug_xml(bytes: &[u8]) -> String {
    fn walk(e: &axml::Element, d: usize, out: &mut String) {
        out.push_str(&format!("{}<{}", "  ".repeat(d), e.name));
        for a in &e.attrs {
            out.push_str(&format!(" {}[{:x}]={:?}", a.name, a.id, a.value));
        }
        out.push_str(">\n");
        for c in &e.children {
            walk(c, d + 1, out);
        }
    }
    let mut s = String::new();
    if let Some(r) = axml::parse(bytes) {
        walk(&r, 0, &mut s);
    }
    s
}

/// Test hook: runs the binary parsers on arbitrary bytes (must never panic).
#[doc(hidden)]
pub fn parse_any(bytes: &[u8]) {
    let _ = axml::parse(bytes);
    let _ = arsc::Table::parse(bytes);
    let _ = sign::pkcs7_cert(bytes);
    let _ = sign::scheme_cert(bytes);
    let _ = sign::block_pairs(bytes);
}

/// Any PNG/WebP/JPEG as a square icon (used for the generic file icon).
pub fn icon_from_image(bytes: &[u8], size: u32) -> Option<Icon> {
    render::from_image_bytes(bytes, size.clamp(16, 1024))
}
