//! Loads the extension the way Explorer does (class factory → interfaces) and
//! asks it for a thumbnail, icons and a tooltip. Runs on Windows in CI with a
//! real package: APKPEEK_SAMPLE=path\to\app.apk cargo test

#![cfg(windows)]

use std::ffi::c_void;
use std::ptr::null_mut;

use apkpeek_shell::{CLSID_APKPEEK, DllGetClassObject};
use windows::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW, HBITMAP};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, IClassFactory, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::IInitializeWithStream;
use windows::Win32::UI::Shell::{IExtractIconW, IQueryInfo, IThumbnailProvider, QITIPF_DEFAULT, SHCreateStreamOnFileEx, WTS_ALPHATYPE};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};
use windows::core::{HSTRING, Interface, PCWSTR};

fn create<T: Interface>() -> T {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut f: *mut c_void = null_mut();
        DllGetClassObject(&CLSID_APKPEEK, &IClassFactory::IID, &mut f).ok().expect("class factory");
        let factory = IClassFactory::from_raw(f);
        factory.CreateInstance::<Option<&windows::core::IUnknown>, T>(None).expect("instance")
    }
}

fn thumbnail(path: &str, size: u32) -> windows::core::Result<(i32, i32)> {
    let init: IInitializeWithStream = create();
    let stream = unsafe { SHCreateStreamOnFileEx(&HSTRING::from(path), STGM_READ.0, 0, false, None)? };
    unsafe { init.Initialize(&stream, STGM_READ.0)? };
    let thumb: IThumbnailProvider = init.cast()?;
    let mut bmp = HBITMAP::default();
    let mut alpha = WTS_ALPHATYPE::default();
    unsafe { thumb.GetThumbnail(size, &mut bmp, &mut alpha)? };
    let mut info = BITMAP::default();
    unsafe {
        GetObjectW(bmp.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut c_void));
        let _ = DeleteObject(bmp.into());
    }
    Ok((info.bmWidth, info.bmHeight))
}

fn icons(path: &str) -> (bool, bool, String) {
    let pf: IPersistFile = create();
    unsafe { pf.Load(&HSTRING::from(path), STGM_READ).expect("load") };
    let ex: IExtractIconW = pf.cast().unwrap();
    let mut loc = [0u16; 260];
    let (mut idx, mut flags) = (0i32, 0u32);
    unsafe { ex.GetIconLocation(0, &mut loc, &mut idx, &mut flags).expect("icon location") };
    let (mut large, mut small) = (HICON::default(), HICON::default());
    let ok = unsafe { ex.Extract(PCWSTR(loc.as_ptr()), idx as u32, Some(&mut large), Some(&mut small), 48 | (16 << 16)) }.is_ok();
    let got = (ok && !large.is_invalid(), ok && !small.is_invalid());
    unsafe {
        let _ = DestroyIcon(large);
        let _ = DestroyIcon(small);
    }
    let tip = pf
        .cast::<IQueryInfo>()
        .ok()
        .and_then(|q| unsafe { q.GetInfoTip(QITIPF_DEFAULT) }.ok())
        .map(|p| unsafe { p.to_string().unwrap_or_default() })
        .unwrap_or_default();
    (got.0, got.1, tip)
}

#[test]
fn real_package() {
    let Ok(path) = std::env::var("APKPEEK_SAMPLE") else {
        eprintln!("APKPEEK_SAMPLE not set — skipped");
        return;
    };
    let (w, h) = thumbnail(&path, 256).expect("thumbnail");
    assert_eq!((w, h), (256, 256));
    let (large, small, tip) = icons(&path);
    assert!(large && small, "icons");
    assert!(!tip.is_empty(), "tooltip");
    println!("tooltip: {tip}");
}

#[test]
fn broken_file_keeps_an_icon() {
    let dir = std::env::temp_dir().join("apkpeek-test");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("broken.apk");
    std::fs::write(&p, b"PK\x03\x04 not really a zip").unwrap();
    let path = p.to_string_lossy().into_owned();
    assert!(thumbnail(&path, 96).is_err(), "no thumbnail for a broken file");
    let (large, small, _) = icons(&path);
    assert!(large && small, "generic icon instead of a blank one");
}
