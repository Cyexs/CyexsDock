# Clipboard history panel: design

Date: 2026-12-18. The user chose text + images and told Claude to make the remaining calls itself.

## Intent

Match PixelPerch's clipboard history so users pick CyexsDock: what you copied, to paste again, pin, search, and drag out. No AI, and no extra idle CPU.

## Approaches

1. **Chosen: listen to the Windows clipboard event.** A hidden Rust window calls `AddClipboardFormatListener`. The thread sleeps in `GetMessageW` until Windows posts `WM_CLIPBOARDUPDATE`, so idle cost is zero. We keep our own list.
2. Read the Windows Win+V history (WinRT). Rejected: it is off by default on many PCs, which leaves the panel empty, and it is limited to 25 items.
3. Poll the sequence number twice a second. Rejected: it wakes the app all the time and undoes the idle CPU work in 1542293.

## Behaviour

- **Captured content:** text (`CF_UNICODETEXT`, at most 20,000 chars kept) and images (`CF_DIB`, saved as PNG). Anything else is ignored.
- **Privacy:** skip any copy that carries one of these clipboard formats:
  - `ExcludeClipboardContentFromMonitorProcessing`;
  - `Clipboard Viewer Ignore`;
  - `CanIncludeInClipboardHistory` = 0 (password managers set this);
  - `CanUploadToCloudClipboard` = 0.
- **Turning it off:** setting `cyexs-panel-clipboard-enabled` is on by default. When off, nothing is recorded and the panel is hidden.
- **Duplicates:** copying the same text again, or an image with the same pixels, moves the existing entry to the top. This also covers re-copying from the panel.
- **Limits:** 200 entries, and 200 MB of images in total. Pinned entries are never evicted; the oldest unpinned entries go first.
- **Storage:**
  - index: `%APPDATA%\com.yerel.kovan\clipboard\history.json`;
  - images: `<id>.png` in the same folder;
  - thumbnails: a small PNG data URL (at most 96 px) kept in the index. The CSP already allows `data:`.
- **Panel:** a new notch panel `clipboard` after `notes`.
  - Search box at the top; the list shows pinned entries first, then newest first.
  - Click an entry: it is copied to the clipboard and a "Kopyalandı" tick shows. The user pastes with Ctrl+V. No automatic paste, so nothing goes into the wrong window.
  - Each entry has a pin button and a delete button.
  - Image entries can be dragged out as the PNG file, using `tauri-plugin-drag` in the same way as the shelf.
  - "Temizle" removes every unpinned entry.
- The Settings > Notch panel list gets the toggle and ordering, as Notes did.

## Left to the builder

Styling follows `NotchNotes.css`. Text in all 6 locale files.
