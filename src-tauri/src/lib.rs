//! APK Peek — the desktop app: reads packages with `apkpeek_core` and hands
//! the results to the web interface in `src/`.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

use apkpeek_core::{Info, Package};
use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::window::Color;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewWindow, Window, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::{Update, UpdaterExt};

/// Window background before the page paints (matches the dark/light theme).
const BG: Color = Color(12, 17, 32, 255);
const BG_LIGHT: Color = Color(244, 246, 251, 255);

const EXTS: [&str; 4] = ["apk", "xapk", "apks", "apkm"];

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn is_package(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).map(|e| EXTS.contains(&e.to_ascii_lowercase().as_str())).unwrap_or(false)
}

fn data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)
}

// ---------------------------------------------------------------- reading packages

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    path: String,
    file: String,
    modified: u64,
    icon: String,
    error: Option<String>,
    #[serde(flatten)]
    info: Info,
}

fn inspect_one(path: &str) -> Item {
    let p = PathBuf::from(path);
    let meta = std::fs::metadata(&p).ok();
    let modified = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let file = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut item = Item { path: path.to_string(), file, modified, icon: String::new(), error: None, info: Info::default() };
    item.info.file_size = meta.map(|m| m.len()).unwrap_or(0);
    match Package::open_path(&p) {
        Ok(mut pkg) => {
            item.info = pkg.info();
            if let Some(icon) = pkg.icon(160) {
                item.icon = data_url(&icon.png());
            }
        }
        Err(apkpeek_core::Error::NotAPackage) => item.error = Some("invalid".into()),
        Err(_) => item.error = Some("unreadable".into()),
    }
    item
}

#[tauri::command]
async fn inspect(path: String) -> Result<Item, String> {
    blocking(move || inspect_one(&path)).await
}

#[tauri::command]
async fn icon(path: String, size: u32) -> Result<String, String> {
    blocking(move || {
        let mut pkg = Package::open_path(Path::new(&path)).map_err(err)?;
        pkg.icon(size).map(|i| data_url(&i.png())).ok_or_else(|| "noicon".to_string())
    })
    .await?
}

/// The scan the interface is waiting for; an older one stops as soon as this changes.
static SCAN: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Serialize)]
struct ScanFound {
    scan: u64,
    files: Vec<String>,
}

/// Expands folders into the packages they hold (optionally including subfolders).
/// Long scans report what they found so far through `scan-found`; the full list is returned at the end.
#[tauri::command]
async fn list_packages(window: WebviewWindow, paths: Vec<String>, deep: bool, scan: u64) -> Result<Vec<String>, String> {
    SCAN.store(scan, Ordering::SeqCst);
    blocking(move || {
        let mut s = Scan { window, id: scan, deep, out: Vec::new(), sent: 0, last: Instant::now() };
        let mut opened = paths.is_empty();
        for p in paths {
            let p = PathBuf::from(p);
            if p.is_dir() {
                opened = true;
                s.walk(&p, 0);
            } else if is_package(&p) {
                opened = true;
                s.out.push(p.to_string_lossy().into_owned());
            }
        }
        if !opened {
            return Err("missing".to_string());
        }
        let mut out = s.out;
        out.sort_by_key(|s| s.to_lowercase());
        out.dedup();
        Ok(out)
    })
    .await?
}

struct Scan {
    window: WebviewWindow,
    id: u64,
    deep: bool,
    out: Vec<String>,
    sent: usize,
    last: Instant,
}

impl Scan {
    fn walk(&mut self, dir: &Path, depth: u32) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            if SCAN.load(Ordering::Relaxed) != self.id {
                return;
            }
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() && self.deep && depth < 12 && !ft.is_symlink() {
                self.walk(&p, depth + 1);
            } else if ft.is_file() && is_package(&p) && self.out.len() < 20_000 {
                self.out.push(p.to_string_lossy().into_owned());
            }
            self.report();
        }
    }

    fn report(&mut self) {
        if self.out.len() > self.sent && self.last.elapsed() >= Duration::from_millis(150) {
            let files = self.out[self.sent..].to_vec();
            self.sent = self.out.len();
            self.last = Instant::now();
            let _ = self.window.emit("scan-found", ScanFound { scan: self.id, files });
        }
    }
}

// ---------------------------------------------------------------- files and folders

#[tauri::command]
async fn pick_files(window: WebviewWindow, title: String) -> Vec<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title(title)
        .add_filter("Android", &EXTS)
        .pick_files(move |f| {
            let _ = tx.send(f.unwrap_or_default());
        });
    blocking(move || rx.recv().unwrap_or_default())
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|f| f.into_path().ok().map(|p| p.to_string_lossy().into_owned()))
        .collect()
}

#[tauri::command]
async fn pick_folder(window: WebviewWindow, title: String, start: Option<String>) -> Option<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut d = window.dialog().file().set_parent(&window).set_title(title);
    if let Some(dir) = start {
        d = d.set_directory(dir);
    }
    d.pick_folder(move |f| {
        let _ = tx.send(f);
    });
    blocking(move || rx.recv().ok().flatten()).await.ok().flatten().and_then(|f| f.into_path().ok()).map(|p| p.to_string_lossy().into_owned())
}

/// Removes characters Windows does not allow in file names.
fn safe_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '-' } else { c })
        .collect();
    let s = s.trim().trim_end_matches(['.', ' ']).to_string();
    if s.is_empty() { "app".into() } else { s.chars().take(180).collect() }
}

#[tauri::command]
fn rename_file(path: String, name: String) -> Result<String, String> {
    let from = PathBuf::from(&path);
    if !from.is_file() {
        return Err("notfound".into());
    }
    let ext = from.extension().and_then(|e| e.to_str()).unwrap_or("apk").to_string();
    let mut base = safe_name(&name);
    if let Some(stripped) = base.strip_suffix(&format!(".{ext}")) {
        base = stripped.to_string();
    }
    let to = from.with_file_name(format!("{base}.{ext}"));
    if to == from {
        return Ok(path);
    }
    // Same name in a different letter case is the same file on Windows.
    let same_file = to.to_string_lossy().to_lowercase() == from.to_string_lossy().to_lowercase();
    if to.exists() && !same_file {
        return Err("exists".into());
    }
    std::fs::rename(&from, &to).map_err(|e| io_code(&e))?;
    Ok(to.to_string_lossy().into_owned())
}

/// Why Windows refused, as a word the interface explains.
fn io_code(e: &std::io::Error) -> String {
    match (e.raw_os_error(), e.kind()) {
        (Some(32 | 33), _) => "inuse",
        (_, std::io::ErrorKind::PermissionDenied) => "denied",
        (_, std::io::ErrorKind::NotFound) => "notfound",
        (Some(39 | 112), _) | (_, std::io::ErrorKind::StorageFull) => "full",
        _ => return format!("failed:{}", e.raw_os_error().unwrap_or(0)),
    }
    .into()
}

/// Gives a renamed file its old name back.
#[tauri::command]
fn rename_back(path: String, old: String) -> Result<(), String> {
    let (from, to) = (PathBuf::from(path), PathBuf::from(old));
    if from.parent() != to.parent() || !is_package(&to) {
        return Err("failed:0".into());
    }
    let same_file = to.to_string_lossy().to_lowercase() == from.to_string_lossy().to_lowercase();
    if to.exists() && !same_file {
        return Err("exists".into());
    }
    std::fs::rename(from, to).map_err(|e| io_code(&e))
}

/// Moves a package to the Recycle Bin. Never deletes for good: where there is no
/// Recycle Bin (network drives) the file stays, and the answer is false.
/// `keep` is the copy that makes this one unnecessary: it must still be there.
#[tauri::command]
async fn recycle(path: String, keep: String) -> Result<bool, String> {
    blocking(move || {
        let (p, k) = (Path::new(&path), Path::new(&keep));
        p != k && is_package(p) && p.is_file() && k.is_file() && trash::delete(p).is_ok() && !p.exists()
    })
    .await
}

/// ICO with PNG images (Windows Vista and later read these).
fn ico(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0, 0, 1, 0];
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, png) in images {
        let b = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[b, b, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in images {
        out.extend_from_slice(png);
    }
    out
}

fn icon_file(path: &str, size: u32, format: &str) -> Result<Vec<u8>, String> {
    let mut pkg = Package::open_path(Path::new(path)).map_err(|_| "unreadable".to_string())?;
    if format == "ico" {
        let mut imgs = Vec::new();
        for s in [16, 24, 32, 48, 64, 128, 256] {
            imgs.push((s, pkg.icon(s).ok_or("noicon")?.png()));
        }
        Ok(ico(&imgs))
    } else {
        Ok(pkg.icon(size).ok_or("noicon")?.png())
    }
}

#[tauri::command]
async fn save_icon(window: WebviewWindow, path: String, size: u32, format: String, name: String, title: String) -> Result<Option<String>, String> {
    let ext = if format == "ico" { "ico" } else { "png" };
    let dir = Path::new(&path).parent().map(Path::to_path_buf);
    let (tx, rx) = std::sync::mpsc::channel();
    let mut d = window.dialog().file().set_parent(&window).set_title(title).set_file_name(format!("{}.{ext}", safe_name(&name))).add_filter(ext.to_uppercase(), &[ext]);
    if let Some(dir) = dir {
        d = d.set_directory(dir);
    }
    d.save_file(move |f| {
        let _ = tx.send(f);
    });
    let Some(dest) = blocking(move || rx.recv().ok().flatten()).await?.and_then(|f| f.into_path().ok()) else { return Ok(None) };
    blocking(move || {
        let bytes = icon_file(&path, size, &format)?;
        std::fs::write(&dest, bytes).map_err(|e| io_code(&e))?;
        Ok(Some(dest.to_string_lossy().into_owned()))
    })
    .await?
}

/// Saves one package's icon in a folder, under a free name.
#[tauri::command]
async fn export_icon(path: String, folder: String, name: String, size: u32, format: String) -> Result<(), String> {
    blocking(move || {
        let ext = if format == "ico" { "ico" } else { "png" };
        let base = safe_name(&name);
        let bytes = icon_file(&path, size, &format)?;
        let mut dest = Path::new(&folder).join(format!("{base}.{ext}"));
        let mut n = 2;
        while dest.exists() {
            dest = Path::new(&folder).join(format!("{base} ({n}).{ext}"));
            n += 1;
        }
        std::fs::write(&dest, bytes).map_err(|e| io_code(&e))
    })
    .await?
}

/// Opens a folder, or shows a file selected in its folder.
#[tauri::command]
fn show_in_folder(app: AppHandle, path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err("notfound".into());
    }
    if p.is_dir() { app.opener().open_path(path, None::<&str>).map_err(err) } else { app.opener().reveal_item_in_dir(&p).map_err(err) }
}

#[tauri::command]
fn open_link(app: AppHandle, url: String) -> Result<(), String> {
    let allowed = url.starts_with("mailto:") || url.starts_with("https://github.com/Napbeatz/APK-Peek");
    if !allowed {
        return Err("blocked".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(err)
}

/// Asks Windows to redraw file icons (new icons on APK files show up at once).
#[tauri::command]
async fn refresh_explorer() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = blocking(|| {
            let _ = std::process::Command::new("ie4uinit.exe").arg("-show").creation_flags(CREATE_NO_WINDOW).status();
        })
        .await;
    }
}

// ---------------------------------------------------------------- window

/// Files and folders the app was opened with ("Open with", double-click, drag on the icon).
#[derive(Default)]
struct LaunchItems(Mutex<Vec<String>>);

fn items_from_args(args: &[String], cwd: &Path) -> Vec<String> {
    args.iter()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .map(|a| {
            let p = PathBuf::from(a);
            if p.is_absolute() { p } else { cwd.join(p) }
        })
        .filter(|p| p.is_dir() || is_package(p))
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

#[tauri::command]
fn launch_items(state: State<'_, LaunchItems>) -> Vec<String> {
    std::mem::take(&mut *state.0.lock().unwrap())
}

// ---------------------------------------------------------------- the window's place

/// The size kept is the one from before it was maximized.
#[derive(Clone, Copy, Serialize, Deserialize)]
struct Place {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    max: bool,
}
#[derive(Default)]
struct WinPlace(Mutex<Option<Place>>);

fn place_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_local_data_dir().ok().map(|d| d.join("window.json"))
}

fn place_now(w: &Window) -> Option<Place> {
    let (o, z) = (w.outer_position().ok()?, w.inner_size().ok()?);
    Some(Place { x: o.x, y: o.y, w: z.width, h: z.height, max: false })
}

/// No place saved, or its screen is gone: the window opens in the middle.
fn place_apply(w: &WebviewWindow) {
    let app = w.app_handle();
    let saved: Option<Place> = place_file(app).and_then(|f| std::fs::read(f).ok()).and_then(|t| serde_json::from_slice(&t).ok());
    let on_screen = |p: &Place| {
        // The middle of the title bar must be reachable, to drag the window by it.
        let (cx, cy) = (p.x + p.w as i32 / 2, p.y + 20);
        w.available_monitors().unwrap_or_default().iter().any(|m| {
            let (o, z) = (m.position(), m.size());
            cx >= o.x && cx < o.x + z.width as i32 && cy >= o.y && cy < o.y + z.height as i32
        })
    };
    let place = match saved.filter(|p| p.w >= 400 && p.h >= 300 && on_screen(p)) {
        Some(p) => {
            let _ = w.set_position(PhysicalPosition::new(p.x, p.y));
            let _ = w.set_size(PhysicalSize::new(p.w, p.h));
            if p.max {
                let _ = w.maximize();
            }
            Some(p)
        }
        None => place_now(&w.as_ref().window()),
    };
    *app.state::<WinPlace>().0.lock().unwrap() = place;
}

fn place_event(w: &Window, event: &WindowEvent) {
    match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            if !w.is_visible().unwrap_or(false) || w.is_minimized().unwrap_or(true) {
                return;
            }
            // Ask the window first: the lock is not held while talking to it.
            let max = w.is_maximized().unwrap_or(false);
            let now = if max { None } else { place_now(w) };
            let state = w.app_handle().state::<WinPlace>();
            let mut last = state.0.lock().unwrap();
            if let Some(p) = now {
                *last = Some(p);
            } else if let (true, Some(p)) = (max, last.as_mut()) {
                p.max = true;
            }
        }
        WindowEvent::Destroyed => {
            let last = *w.app_handle().state::<WinPlace>().0.lock().unwrap();
            if let (Some(p), Some(f)) = (last, place_file(w.app_handle())) {
                let _ = f.parent().map(std::fs::create_dir_all);
                let _ = std::fs::write(f, serde_json::to_vec(&p).unwrap_or_default());
            }
        }
        _ => {}
    }
}

/// The page is ready: show the window now so it never flashes white.
#[tauri::command]
fn app_ready(window: WebviewWindow, dark: Option<bool>) {
    let _ = window.set_background_color(Some(if dark.unwrap_or(true) { BG } else { BG_LIGHT }));
    let _ = window.show();
    let _ = window.set_focus();
}

#[tauri::command]
fn window_theme(window: WebviewWindow, dark: bool) {
    let _ = window.set_background_color(Some(if dark { BG } else { BG_LIGHT }));
}

/// Safety net: show the window even if the page never reports ready.
fn show_later(w: WebviewWindow) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(2500));
        if !w.is_visible().unwrap_or(true) {
            let _ = w.show();
            let _ = w.set_focus();
        }
    });
}

// ---------------------------------------------------------------- updates

#[derive(Default)]
struct PendingUpdate(Mutex<Option<Update>>);
static AUTO_CHECKED: AtomicBool = AtomicBool::new(false);

#[derive(Serialize)]
struct UpdateInfo {
    version: String,
    notes: String,
}

#[tauri::command]
async fn check_update(app: AppHandle, pending: State<'_, PendingUpdate>, auto: Option<bool>) -> Result<Option<UpdateInfo>, String> {
    if auto.unwrap_or(false) && AUTO_CHECKED.swap(true, Ordering::SeqCst) {
        return Ok(None);
    }
    let update = app.updater().map_err(err)?.check().await.map_err(err)?;
    let info = update.as_ref().map(|u| UpdateInfo { version: u.version.clone(), notes: u.body.clone().unwrap_or_default() });
    *pending.0.lock().unwrap() = update;
    Ok(info)
}

#[tauri::command]
async fn install_update(window: WebviewWindow, pending: State<'_, PendingUpdate>) -> Result<(), String> {
    let update = pending.0.lock().unwrap().take().ok_or("noupdate")?;
    let mut done: u64 = 0;
    let w = window.clone();
    let result = update
        .download_and_install(
            move |chunk, total| {
                done += chunk as u64;
                let _ = w.emit("update-progress", (done, total.unwrap_or(0)));
            },
            || {},
        )
        .await;
    if let Err(e) = result {
        *pending.0.lock().unwrap() = Some(update);
        return Err(err(e));
    }
    window.app_handle().restart();
}

// ---------------------------------------------------------------- start

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    let cwd = std::env::current_dir().unwrap_or_default();
    let launch = LaunchItems::default();
    *launch.0.lock().unwrap() = items_from_args(&args, &cwd);

    tauri::Builder::default()
        // Must come first: a second launch (another file opened) is handed to this window.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            let items = items_from_args(&argv, Path::new(&cwd));
            if let Some(w) = app.get_webview_window("main") {
                if !items.is_empty() {
                    // Explorer starts the app once per file. They wait here until the page takes them,
                    // so none is lost while it is still loading.
                    app.state::<LaunchItems>().0.lock().unwrap().extend(items);
                    let _ = w.emit("open-items", ());
                }
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(launch)
        .manage(PendingUpdate::default())
        .manage(WinPlace::default())
        .on_window_event(place_event)
        .setup(|app| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_background_color(Some(BG));
                place_apply(&w);
                show_later(w);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            inspect,
            icon,
            list_packages,
            pick_files,
            pick_folder,
            rename_file,
            rename_back,
            recycle,
            save_icon,
            export_icon,
            show_in_folder,
            open_link,
            refresh_explorer,
            launch_items,
            app_ready,
            window_theme,
            check_update,
            install_update
        ])
        .run(tauri::generate_context!())
        .expect("error while running APK Peek");
}
