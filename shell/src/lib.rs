//! APK Peek — Windows Explorer extension.
//!
//! One small in-process COM object that Explorer loads for .apk, .xapk, .apks
//! and .apkm files:
//!  - thumbnail provider: the app icon in Medium/Large/Extra large views,
//!  - icon handler: the app icon in List/Details/Small views,
//!  - info tip: app name, version and package when hovering a file.
//!
//! The DLL lives inside Explorer, so every entry point catches panics and any
//! failure just means "show the normal icon". Registered per user by the
//! installer (see src-tauri/windows/hooks.nsh).
#![allow(non_snake_case)]
#![cfg(windows)]

use std::sync::Mutex;
use std::ffi::c_void;
use std::hash::{Hash, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicI32, Ordering};

use apkpeek_core::{Icon, Package};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_NOTIMPL, E_POINTER, E_UNEXPECTED, S_FALSE, S_OK,
};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, HBITMAP,
};
use windows::Win32::System::Com::{
    CoTaskMemAlloc, IClassFactory, IClassFactory_Impl, IPersist_Impl, IPersistFile, IPersistFile_Impl, IStream,
    STGM, STREAM_SEEK_CUR, STREAM_SEEK_END, STREAM_SEEK_SET,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithStream, IInitializeWithStream_Impl};
use windows::Win32::UI::Shell::{
    GIL_NOTFILENAME, IExtractIconW, IExtractIconW_Impl, IQueryInfo, IQueryInfo_Impl, IThumbnailProvider,
    IThumbnailProvider_Impl, QITIPF_FLAGS, WTS_ALPHATYPE, WTSAT_ARGB,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};
use windows::core::{BOOL, GUID, HRESULT, IUnknown, Interface, PCWSTR, PWSTR, Ref, Result, implement};

/// Must match the CLSID written by the installer hook.
/// Shown when a package can't be read, so the file never ends up with a blank icon.
const FALLBACK_PNG: &[u8] = include_bytes!("../assets/apk-file.png");

fn icon_or_fallback(pkg: Option<&mut Package>, size: u32) -> Result<Icon> {
    pkg.and_then(|p| p.icon(size))
        .or_else(|| apkpeek_core::icon_from_image(FALLBACK_PNG, size))
        .ok_or_else(|| E_FAIL.into())
}

pub const CLSID_APKPEEK: GUID = GUID::from_u128(0x5b2f8c41_7d3e_4a96_b1c8_9e0f4a6d2c73);

static LOCKS: AtomicI32 = AtomicI32::new(0);
static OBJECTS: AtomicI32 = AtomicI32::new(0);

/// Runs `f`, turning a panic into an ordinary failure.
fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(E_FAIL.into()))
}

/// Holds a value for one COM object. The object is registered as apartment-threaded,
/// so Windows only calls it from the thread that created it.
struct Slot<T>(Mutex<Option<T>>);
unsafe impl<T> Send for Slot<T> {}
unsafe impl<T> Sync for Slot<T> {}

impl<T: Clone> Slot<T> {
    fn new() -> Self {
        Self(Mutex::new(None))
    }
    fn get(&self) -> Option<T> {
        self.0.lock().ok().and_then(|g| g.clone())
    }
    fn set(&self, v: Option<T>) {
        if let Ok(mut g) = self.0.lock() {
            *g = v;
        }
    }
}

#[implement(IThumbnailProvider, IInitializeWithStream, IPersistFile, IExtractIconW, IQueryInfo)]
struct Handler {
    stream: Slot<IStream>,
    path: Slot<PathBuf>,
}

impl Handler {
    fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Self { stream: Slot::new(), path: Slot::new() }
    }

    fn open(&self) -> Result<Package> {
        if let Some(p) = self.path.get() {
            return Package::open_path_small(&p).map_err(|_| E_FAIL.into());
        }
        let stream = self.stream.get().ok_or(windows::core::Error::from(E_UNEXPECTED))?;
        let size = {
            let mut s = StreamReader(stream.clone());
            let n = s.seek(SeekFrom::End(0)).map_err(|_| E_FAIL)?;
            s.seek(SeekFrom::Start(0)).map_err(|_| E_FAIL)?;
            n
        };
        Package::open(Box::new(std::io::BufReader::with_capacity(64 * 1024, StreamReader(stream))), size)
            .map_err(|_| E_FAIL.into())
    }
}

impl Drop for Handler {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

// ------------------------------------------------------------ thumbnails

impl IInitializeWithStream_Impl for Handler_Impl {
    fn Initialize(&self, pstream: Ref<IStream>, _grfmode: u32) -> Result<()> {
        self.stream.set(pstream.cloned());
        Ok(())
    }
}

impl IThumbnailProvider_Impl for Handler_Impl {
    fn GetThumbnail(&self, cx: u32, phbmp: *mut HBITMAP, pdwalpha: *mut WTS_ALPHATYPE) -> Result<()> {
        if phbmp.is_null() {
            return Err(E_POINTER.into());
        }
        guard(|| {
            let mut pkg = self.open()?;
            let icon = pkg.icon(cx.clamp(16, 1024)).ok_or(windows::core::Error::from(E_FAIL))?;
            let bmp = dib(&icon, true)?;
            unsafe {
                *phbmp = bmp;
                if !pdwalpha.is_null() {
                    *pdwalpha = WTSAT_ARGB;
                }
            }
            Ok(())
        })
    }
}

/// Reads Explorer's stream directly, so big packages are never copied whole.
struct StreamReader(IStream);

impl Read for StreamReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut got = 0u32;
        let want = buf.len().min(u32::MAX as usize) as u32;
        let hr = unsafe { self.0.Read(buf.as_mut_ptr() as *mut c_void, want, Some(&mut got)) };
        if hr.is_err() {
            return Err(std::io::Error::other("stream read failed"));
        }
        Ok(got as usize)
    }
}

impl Seek for StreamReader {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        let (off, origin) = match pos {
            SeekFrom::Start(n) => (n as i64, STREAM_SEEK_SET),
            SeekFrom::End(n) => (n, STREAM_SEEK_END),
            SeekFrom::Current(n) => (n, STREAM_SEEK_CUR),
        };
        let mut newpos = 0u64;
        unsafe { self.0.Seek(off, origin, Some(&mut newpos)) }.map_err(|_| std::io::Error::other("stream seek failed"))?;
        Ok(newpos)
    }
}

/// Top-down 32-bit DIB. Thumbnails take premultiplied alpha; icons take straight alpha.
fn dib(icon: &Icon, premultiplied: bool) -> Result<HBITMAP> {
    let s = icon.size;
    let px = if premultiplied {
        icon.bgra_premultiplied()
    } else {
        let mut v = icon.rgba();
        for p in v.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
        v
    };
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: s as i32,
            biHeight: -(s as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = null_mut();
    let bmp = unsafe { CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)? };
    if bits.is_null() {
        return Err(E_FAIL.into());
    }
    let n = ((s as usize) * (s as usize) * 4).min(px.len());
    unsafe { std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u8, n) };
    Ok(bmp)
}

// ------------------------------------------------------------ file-based handlers

impl IPersist_Impl for Handler_Impl {
    fn GetClassID(&self) -> Result<GUID> {
        Ok(CLSID_APKPEEK)
    }
}

impl IPersistFile_Impl for Handler_Impl {
    fn IsDirty(&self) -> HRESULT {
        S_FALSE
    }

    fn Load(&self, pszfilename: &PCWSTR, _dwmode: STGM) -> Result<()> {
        if pszfilename.is_null() {
            return Err(E_POINTER.into());
        }
        let path = unsafe { pszfilename.to_string() }.map_err(|_| E_FAIL)?;
        self.path.set(Some(PathBuf::from(path)));
        Ok(())
    }

    fn Save(&self, _f: &PCWSTR, _r: BOOL) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn SaveCompleted(&self, _f: &PCWSTR) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetCurFile(&self) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }
}

impl IExtractIconW_Impl for Handler_Impl {
    /// A key from the file's path, size and date, so Explorer's icon cache
    /// refreshes when the file changes — without opening the package here.
    fn GetIconLocation(&self, _uflags: u32, psziconfile: PWSTR, cchmax: u32, piindex: *mut i32, pwflags: *mut u32) -> Result<()> {
        if psziconfile.is_null() || piindex.is_null() || pwflags.is_null() {
            return Err(E_POINTER.into());
        }
        guard(|| {
            let path = self.path.get().ok_or(windows::core::Error::from(E_UNEXPECTED))?;
            let meta = std::fs::metadata(&path).map_err(|_| E_FAIL)?;
            let mut h = std::collections::hash_map::DefaultHasher::new();
            path.to_string_lossy().to_lowercase().hash(&mut h);
            meta.len().hash(&mut h);
            meta.modified().ok().hash(&mut h);
            let key: Vec<u16> = format!("apkpeek:{:016x}", h.finish()).encode_utf16().chain([0]).collect();
            if key.len() > cchmax as usize {
                return Err(E_FAIL.into());
            }
            unsafe {
                std::ptr::copy_nonoverlapping(key.as_ptr(), psziconfile.0, key.len());
                *piindex = 0;
                *pwflags = GIL_NOTFILENAME;
            }
            Ok(())
        })
    }

    fn Extract(&self, _pszfile: &PCWSTR, _niconindex: u32, phiconlarge: *mut HICON, phiconsmall: *mut HICON, niconsize: u32) -> Result<()> {
        guard(|| {
            // Never leave the file without an icon: fall back to a generic APK icon.
            let mut pkg = catch_unwind(AssertUnwindSafe(|| self.open().ok())).ok().flatten();
            let large = (niconsize & 0xffff).clamp(16, 256);
            let small = (niconsize >> 16).clamp(16, 256);
            if !phiconlarge.is_null() {
                let i = icon_or_fallback(pkg.as_mut(), large)?;
                unsafe { *phiconlarge = hicon(&i)? };
            }
            if !phiconsmall.is_null() {
                let i = icon_or_fallback(pkg.as_mut(), small)?;
                unsafe { *phiconsmall = hicon(&i)? };
            }
            Ok(())
        })
    }
}

fn hicon(icon: &Icon) -> Result<HICON> {
    let color = dib(icon, false)?;
    let s = icon.size as i32;
    let mask = unsafe { CreateBitmap(s, s, 1, 1, None) };
    let info = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
    let result = unsafe { CreateIconIndirect(&info) };
    unsafe {
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
    }
    result
}

impl IQueryInfo_Impl for Handler_Impl {
    fn GetInfoTip(&self, _dwflags: &QITIPF_FLAGS) -> Result<PWSTR> {
        guard(|| {
            let pkg = self.open()?;
            let i = pkg.info();
            let arabic = unsafe { GetUserDefaultUILanguage() } & 0x3ff == 0x01;
            let name = if arabic && !i.label_ar.is_empty() { &i.label_ar } else if !i.label_en.is_empty() { &i.label_en } else { &i.label };
            let android = android_name(i.min_sdk);
            let text = if arabic {
                format!("{name}\nالإصدار: {}\nالحزمة: {}\nيعمل على: أندرويد {android} أو أحدث", i.version_name, i.package)
            } else {
                format!("{name}\nVersion: {}\nPackage: {}\nRuns on: Android {android} or newer", i.version_name, i.package)
            };
            to_task_mem(&text)
        })
    }

    fn GetInfoFlags(&self) -> Result<u32> {
        Ok(0)
    }
}

fn android_name(sdk: i64) -> String {
    let name = match sdk {
        ..=8 => "2.2",
        9..=10 => "2.3",
        11..=13 => "3",
        14..=15 => "4.0",
        16 => "4.1",
        17 => "4.2",
        18 => "4.3",
        19..=20 => "4.4",
        21 => "5.0",
        22 => "5.1",
        23 => "6",
        24 => "7.0",
        25 => "7.1",
        26 => "8.0",
        27 => "8.1",
        28 => "9",
        29 => "10",
        30 => "11",
        31 => "12",
        32 => "12L",
        33 => "13",
        34 => "14",
        35 => "15",
        36 => "16",
        n => return (n - 20).to_string(),
    };
    name.into()
}

fn to_task_mem(s: &str) -> Result<PWSTR> {
    let w: Vec<u16> = s.encode_utf16().chain([0]).collect();
    let p = unsafe { CoTaskMemAlloc(w.len() * 2) } as *mut u16;
    if p.is_null() {
        return Err(E_FAIL.into());
    }
    unsafe { std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len()) };
    Ok(PWSTR(p))
}

// ------------------------------------------------------------ class factory

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, riid: *const GUID, ppv: *mut *mut c_void) -> Result<()> {
        if ppv.is_null() || riid.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *ppv = null_mut() };
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let obj: IUnknown = Handler::new().into();
        unsafe { obj.query(riid, ppv).ok() }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, Ordering::SeqCst);
        } else {
            LOCKS.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

// ------------------------------------------------------------ DLL exports

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(rclsid: *const GUID, riid: *const GUID, ppv: *mut *mut c_void) -> HRESULT {
    if ppv.is_null() || rclsid.is_null() || riid.is_null() {
        return E_POINTER;
    }
    unsafe {
        *ppv = null_mut();
        if *rclsid != CLSID_APKPEEK {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = Factory.into();
        factory.query(riid, ppv)
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if LOCKS.load(Ordering::SeqCst) <= 0 && OBJECTS.load(Ordering::SeqCst) <= 0 { S_OK } else { S_FALSE }
}

// Keep the interface types referenced so the `implement` list stays in sync.
#[allow(dead_code)]
fn _interfaces(_: IThumbnailProvider, _: IInitializeWithStream, _: IPersistFile, _: IExtractIconW, _: IQueryInfo) {}
