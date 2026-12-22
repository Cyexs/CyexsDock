//! Clipboard history: a hidden message-only window hears WM_CLIPBOARDUPDATE, so the
//! thread sleeps until something is copied. Text and images are kept in
//! %APPDATA%\com.yerel.kovan\clipboard (history.json plus one PNG per image).

use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
    OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT};

pub const MAX_ITEMS: usize = 200;
pub const MAX_IMAGE_BYTES: u64 = 200 * 1024 * 1024;
const MAX_TEXT_CHARS: usize = 20_000;
const THUMB_PX: u32 = 96;
/// Bigger copies are skipped: an 8K screenshot is about 130 MB.
const MAX_READ_BYTES: usize = 256 * 1024 * 1024;
const WM_CLIPBOARDUPDATE: u32 = 0x031D;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClipItem {
    pub id: u64,
    /// "text" or "image"
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb: Option<String>,
    #[serde(default)]
    pub w: u32,
    #[serde(default)]
    pub h: u32,
    /// Size of the PNG on disk; 0 for text.
    #[serde(default)]
    pub bytes: u64,
    /// Content hash as a string: JS numbers cannot hold every u64.
    pub hash: String,
    #[serde(default)]
    pub pinned: bool,
    pub time: i64,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(true);
static STORE: Mutex<Option<Vec<ClipItem>>> = Mutex::new(None);

/// Puts `item` at the front. The same content already in the list moves up instead
/// (keeping its id and pin). Then drops the oldest unpinned entries over the limits.
/// Returns what was dropped, so their PNG files can be deleted.
pub fn push(items: &mut Vec<ClipItem>, mut item: ClipItem) -> Vec<ClipItem> {
    if let Some(pos) = items.iter().position(|x| x.kind == item.kind && x.hash == item.hash) {
        let old = items.remove(pos);
        item.id = old.id;
        item.pinned = old.pinned;
    }
    items.insert(0, item);
    evict(items)
}

fn evict(items: &mut Vec<ClipItem>) -> Vec<ClipItem> {
    let mut dropped = Vec::new();
    loop {
        let image_bytes: u64 = items.iter().filter(|x| x.kind == "image").map(|x| x.bytes).sum();
        let over_count = items.len() > MAX_ITEMS;
        let over_bytes = image_bytes > MAX_IMAGE_BYTES;
        if !over_count && !over_bytes {
            break;
        }
        let victim = items
            .iter()
            .rposition(|x| !x.pinned && (over_count || x.kind == "image"));
        match victim {
            Some(pos) => dropped.push(items.remove(pos)),
            None => break,
        }
    }
    dropped
}

pub fn next_id(items: &[ClipItem]) -> u64 {
    items.iter().map(|x| x.id).max().unwrap_or(0) + 1
}

fn hash_of(bytes: &[u8]) -> String {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn dir() -> Option<PathBuf> {
    let dir = APP.get()?.path().app_data_dir().ok()?.join("clipboard");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

fn png_path(id: u64) -> Option<PathBuf> {
    dir().map(|d| d.join(format!("{id}.png")))
}

fn with_store<R>(f: impl FnOnce(&mut Vec<ClipItem>) -> R) -> Option<R> {
    let mut guard = STORE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        let file = dir()?.join("history.json");
        let loaded = match std::fs::read_to_string(&file) {
            Ok(s) => serde_json::from_str::<Vec<ClipItem>>(&s).unwrap_or_else(|_| {
                // Keep an unreadable history aside instead of overwriting it.
                let _ = std::fs::rename(&file, file.with_extension("json.bad"));
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        *guard = Some(loaded);
    }
    Some(f(guard.as_mut()?))
}

fn save(items: &[ClipItem]) {
    let Some(d) = dir() else { return };
    let Ok(json) = serde_json::to_string(items) else { return };
    // Write then rename, so a crash mid-write never leaves a broken history.
    let tmp = d.join("history.json.tmp");
    if std::fs::write(&tmp, json).is_ok() {
        let _ = std::fs::rename(&tmp, d.join("history.json"));
    }
}

fn remove_files(dropped: &[ClipItem]) {
    for item in dropped.iter().filter(|x| x.kind == "image") {
        if let Some(p) = png_path(item.id) {
            let _ = std::fs::remove_file(p);
        }
    }
}

fn changed() {
    if let Some(app) = APP.get() {
        let _ = app.emit("clip-changed", ());
    }
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn start(app: AppHandle) {
    let on = crate::commands::load_settings(app.clone())
        .ok()
        .and_then(|s| s.get("cyexs-panel-clipboard-enabled").cloned())
        .map(|v| v != serde_json::json!(false) && v != serde_json::json!("false"))
        .unwrap_or(true);
    set_enabled(on);
    let _ = APP.set(app);
    std::thread::spawn(|| unsafe {
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DispatchMessageW, GetMessageW, RegisterClassW, HWND_MESSAGE, MSG, WINDOW_EX_STYLE,
            WINDOW_STYLE, WNDCLASSW,
        };
        let class = windows::core::w!("CyexsClipboardListener");
        let instance = GetModuleHandleW(None).unwrap_or_default().into();
        let wc = WNDCLASSW { lpfnWndProc: Some(clip_proc), hInstance: instance, lpszClassName: class, ..Default::default() };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            windows::core::PCWSTR::null(),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        ) else {
            return;
        };
        if AddClipboardFormatListener(hwnd).is_err() {
            return;
        }
        let mut msg = MSG::default();
        // -1 means an error and would loop forever as a plain bool.
        while GetMessageW(&mut msg, Some(hwnd), 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    });
}

unsafe extern "system" fn clip_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        if ENABLED.load(Ordering::Relaxed) {
            // A panic here must not unwind into Windows.
            let _ = std::panic::catch_unwind(|| capture(hwnd));
        }
        return LRESULT(0);
    }
    windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// The clipboard is often still held by the app that just wrote it: retry briefly.
fn open(owner: Option<HWND>) -> bool {
    for _ in 0..10 {
        if unsafe { OpenClipboard(owner) }.is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    false
}

fn format(name: &str) -> u32 {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { RegisterClipboardFormatW(windows::core::PCWSTR(wide.as_ptr())) }
}

/// Bytes of one clipboard format. The clipboard must be open.
fn read_bytes(fmt: u32) -> Option<Vec<u8>> {
    unsafe {
        let handle = GetClipboardData(fmt).ok()?;
        let global = HGLOBAL(handle.0);
        let size = GlobalSize(global);
        if size > MAX_READ_BYTES {
            return None;
        }
        let ptr = GlobalLock(global) as *const u8;
        if ptr.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
        let _ = GlobalUnlock(global);
        Some(bytes)
    }
}

/// Password managers and other private sources mark their copies with these formats.
fn is_private() -> bool {
    let present = |name: &str| unsafe { IsClipboardFormatAvailable(format(name)) }.is_ok();
    if present("ExcludeClipboardContentFromMonitorProcessing") || present("Clipboard Viewer Ignore") {
        return true;
    }
    ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"].iter().any(|name| {
        present(name)
            && read_bytes(format(name))
                .map(|b| b.len() >= 4 && u32::from_le_bytes([b[0], b[1], b[2], b[3]]) == 0)
                .unwrap_or(false)
    })
}

enum Copied {
    Text(String),
    Image(Vec<u8>),
}

fn capture(hwnd: HWND) {
    if !open(Some(hwnd)) {
        return;
    }
    let copied = if is_private() {
        None
    } else if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32) }.is_ok() {
        read_bytes(CF_UNICODETEXT.0 as u32).map(|b| Copied::Text(utf16_text(&b)))
    } else if unsafe { IsClipboardFormatAvailable(CF_DIB.0 as u32) }.is_ok() {
        read_bytes(CF_DIB.0 as u32).map(Copied::Image)
    } else {
        None
    };
    let _ = unsafe { CloseClipboard() };
    // Decode and save after closing, so other apps are not kept waiting.
    let added = match copied {
        Some(Copied::Text(text)) => add_text(text),
        Some(Copied::Image(dib)) => add_image(&dib),
        None => false,
    };
    if added {
        changed();
    }
}

fn utf16_text(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
    String::from_utf16_lossy(&units)
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn add_text(text: String) -> bool {
    if text.trim().is_empty() {
        return false;
    }
    let text: String = text.chars().take(MAX_TEXT_CHARS).collect();
    let hash = hash_of(text.as_bytes());
    with_store(|items| {
        let item = ClipItem {
            id: next_id(items),
            kind: "text".into(),
            text: Some(text),
            thumb: None,
            w: 0,
            h: 0,
            bytes: 0,
            hash,
            pinned: false,
            time: now_ms(),
        };
        let dropped = push(items, item);
        remove_files(&dropped);
        save(items);
    })
    .is_some()
}

/// Prepends the 14-byte BITMAPFILEHEADER a packed DIB lacks, so the BMP decoder can read it.
pub fn dib_to_bmp(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < 40 {
        return None;
    }
    let u32_at = |i: usize| u32::from_le_bytes([dib[i], dib[i + 1], dib[i + 2], dib[i + 3]]);
    let header = u32_at(0) as usize;
    let bit_count = u16::from_le_bytes([dib[14], dib[15]]) as usize;
    let compression = u32_at(16);
    let colors_used = u32_at(32) as usize;
    // BI_BITFIELDS with a plain 40-byte header keeps its three masks after the header.
    let masks = match compression {
        3 if header == 40 => 12,
        6 if header == 40 => 16,
        _ => 0,
    };
    let palette = if bit_count <= 8 { (if colors_used > 0 { colors_used } else { 1 << bit_count }) * 4 } else { colors_used * 4 };
    let offset = 14 + header + masks + palette;
    let mut bmp = Vec::with_capacity(14 + dib.len());
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&((14 + dib.len()) as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&(offset as u32).to_le_bytes());
    bmp.extend_from_slice(dib);
    Some(bmp)
}

fn png_bytes(img: &image::DynamicImage) -> Option<Vec<u8>> {
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

fn add_image(dib: &[u8]) -> bool {
    use base64::Engine;
    let Some(bmp) = dib_to_bmp(dib) else { return false };
    let Ok(img) = image::load_from_memory_with_format(&bmp, image::ImageFormat::Bmp) else { return false };
    let img = image::DynamicImage::ImageRgba8(img.to_rgba8());
    // Without alpha: it does not survive the trip back through CF_DIB, and re-copying must match.
    let hash = hash_of(img.to_rgb8().as_raw());
    let Some(png) = png_bytes(&img) else { return false };
    let thumb = png_bytes(&img.thumbnail(THUMB_PX, THUMB_PX))
        .map(|b| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)));
    with_store(|items| {
        let existing = items.iter().find(|x| x.kind == "image" && x.hash == hash).map(|x| x.id);
        let id = existing.unwrap_or_else(|| next_id(items));
        if existing.is_none() {
            let Some(path) = png_path(id) else { return false };
            if std::fs::write(&path, &png).is_err() {
                return false;
            }
        }
        let item = ClipItem {
            id,
            kind: "image".into(),
            text: None,
            thumb,
            w: img.width(),
            h: img.height(),
            bytes: png.len() as u64,
            hash,
            pinned: false,
            time: now_ms(),
        };
        let dropped = push(items, item);
        remove_files(&dropped);
        save(items);
        true
    })
    .unwrap_or(false)
}

// ---- Writing back to the clipboard ----

fn set_global(fmt: u32, bytes: &[u8]) -> bool {
    unsafe {
        let Ok(global) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else { return false };
        let ptr = GlobalLock(global) as *mut u8;
        if ptr.is_null() {
            let _ = GlobalFree(Some(global));
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        let _ = GlobalUnlock(global);
        // On success the clipboard owns the memory.
        let ok = SetClipboardData(fmt, Some(HANDLE(global.0))).is_ok();
        if !ok {
            let _ = GlobalFree(Some(global));
        }
        ok
    }
}

/// A bottom-up 32-bit BI_RGB DIB, which every Windows app can paste.
pub fn rgba_to_dib(img: &image::RgbaImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let mut dib = Vec::with_capacity(40 + (w * h * 4) as usize);
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(w as i32).to_le_bytes());
    dib.extend_from_slice(&(h as i32).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    dib.extend_from_slice(&(w * h * 4).to_le_bytes());
    dib.extend_from_slice(&[0; 16]); // resolution and palette fields
    for y in (0..h).rev() {
        for x in 0..w {
            let [r, g, b, a] = img.get_pixel(x, y).0;
            dib.extend_from_slice(&[b, g, r, a]);
        }
    }
    dib
}

fn write_clipboard(item: &ClipItem) -> Result<(), String> {
    let image = if item.kind == "image" {
        let path = png_path(item.id).ok_or("no data dir")?;
        let png = std::fs::read(&path).map_err(|e| e.to_string())?;
        let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        Some((png, rgba_to_dib(&img.to_rgba8())))
    } else {
        None
    };
    if !open(None) {
        return Err("clipboard busy".into());
    }
    let ok = unsafe { EmptyClipboard() }.is_ok()
        && match (&image, &item.text) {
            (Some((png, dib)), _) => {
                // PNG keeps transparency for apps that read it; the DIB is for everything else.
                let ok = set_global(CF_DIB.0 as u32, dib);
                let _ = set_global(format("PNG"), png);
                ok
            }
            (None, Some(text)) => {
                let wide: Vec<u8> = text.encode_utf16().chain(std::iter::once(0)).flat_map(|u| u.to_le_bytes()).collect();
                set_global(CF_UNICODETEXT.0 as u32, &wide)
            }
            _ => false,
        };
    let _ = unsafe { CloseClipboard() };
    if ok { Ok(()) } else { Err("clipboard write failed".into()) }
}

// ---- Commands ----

#[tauri::command]
pub fn clip_list() -> Vec<ClipItem> {
    with_store(|items| items.clone()).unwrap_or_default()
}

#[tauri::command]
pub fn clip_copy(id: u64) -> Result<(), String> {
    let item = with_store(|items| items.iter().find(|x| x.id == id).cloned()).flatten().ok_or("not found")?;
    // The listener sees this copy too and moves the entry to the top.
    write_clipboard(&item)
}

#[tauri::command]
pub fn clip_pin(id: u64, pinned: bool) {
    with_store(|items| {
        if let Some(x) = items.iter_mut().find(|x| x.id == id) {
            x.pinned = pinned;
        }
        save(items);
    });
    changed();
}

#[tauri::command]
pub fn clip_delete(id: u64) {
    with_store(|items| {
        let dropped: Vec<ClipItem> = items.iter().filter(|x| x.id == id).cloned().collect();
        items.retain(|x| x.id != id);
        remove_files(&dropped);
        save(items);
    });
    changed();
}

/// Removes every unpinned entry.
#[tauri::command]
pub fn clip_clear() {
    with_store(|items| {
        let dropped: Vec<ClipItem> = items.iter().filter(|x| !x.pinned).cloned().collect();
        items.retain(|x| x.pinned);
        remove_files(&dropped);
        save(items);
    });
    changed();
}

/// The PNG of an image entry, for dragging it out as a file.
#[tauri::command]
pub fn clip_file(id: u64) -> Option<String> {
    let path = png_path(id)?;
    path.exists().then(|| path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(id: u64, hash: &str) -> ClipItem {
        ClipItem { id, kind: "text".into(), text: Some(hash.into()), thumb: None, w: 0, h: 0, bytes: 0, hash: hash.into(), pinned: false, time: id as i64 }
    }

    fn image(id: u64, hash: &str, bytes: u64) -> ClipItem {
        ClipItem { kind: "image".into(), text: None, bytes, ..text(id, hash) }
    }

    #[test]
    fn same_content_moves_to_top_and_keeps_pin() {
        let mut items = vec![text(2, "b"), text(1, "a")];
        items[1].pinned = true;
        let dropped = push(&mut items, text(3, "a"));
        assert!(dropped.is_empty());
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, 1);
        assert!(items[0].pinned);
        assert_eq!(items[0].time, 3);
    }

    #[test]
    fn count_limit_drops_oldest_unpinned() {
        let mut items: Vec<ClipItem> = (1..=MAX_ITEMS as u64).rev().map(|i| text(i, &i.to_string())).collect();
        let last = items.len() - 1;
        items[last].pinned = true; // id 1, the oldest
        let dropped = push(&mut items, text(999, "new"));
        assert_eq!(items.len(), MAX_ITEMS);
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].id, 2);
        assert!(items.iter().any(|x| x.id == 1));
    }

    #[test]
    fn image_bytes_limit_drops_images_not_text() {
        let half = MAX_IMAGE_BYTES / 2 + 1;
        let mut items = vec![text(3, "t"), image(2, "i2", half), image(1, "i1", half)];
        let dropped = push(&mut items, text(4, "u"));
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].id, 1);
        assert!(items.iter().any(|x| x.id == 3));
    }

    #[test]
    fn all_pinned_never_loops() {
        let mut items: Vec<ClipItem> = (1..=MAX_ITEMS as u64 + 1).map(|i| ClipItem { pinned: true, ..text(i, &i.to_string()) }).collect();
        let dropped = evict(&mut items);
        assert!(dropped.is_empty());
        assert_eq!(items.len(), MAX_ITEMS + 1);
    }

    #[test]
    fn dib_round_trip() {
        let mut img = image::RgbaImage::new(3, 2);
        img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        img.put_pixel(2, 1, image::Rgba([0, 0, 255, 255]));
        let bmp = dib_to_bmp(&rgba_to_dib(&img)).unwrap();
        let back = image::load_from_memory_with_format(&bmp, image::ImageFormat::Bmp).unwrap().to_rgba8();
        assert_eq!(back.dimensions(), (3, 2));
        assert_eq!(back.get_pixel(0, 0).0[..3], [255, 0, 0]);
        assert_eq!(back.get_pixel(2, 1).0[..3], [0, 0, 255]);
    }

    #[test]
    fn utf16_stops_at_nul() {
        let bytes: Vec<u8> = "hé".encode_utf16().chain([0, 65]).flat_map(|u| u.to_le_bytes()).collect();
        assert_eq!(utf16_text(&bytes), "hé");
    }
}
