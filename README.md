<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="128" alt="Cyexs logo" />

# Cyexs Dock

**A notch and a dock for Windows.**

[Download](https://github.com/Cyexs/CyexsDock/releases/latest) · [Türkçe](README.tr.md)

<img src="docs/screenshots/island.png" alt="Notch showing the time and now playing" />
<br />
<img src="docs/screenshots/dock.png" alt="Dock with pinned apps" />

</div>

Cyexs Dock is a modified version of [kua8/Nectar](https://github.com/kua8/Nectar) (v1.10.0). Most of the design and code belongs to Nectar; this repository adds the changes listed below. Licensed under GPL-3.0 (see [LICENSE](LICENSE)).

## What's different from Nectar

- **Notifications in the notch:** Windows notifications open in the notch with the app icon. Hover to expand, click to open the app that sent it.
- **System tray in the dock:** Wi-Fi, volume, battery and the hidden-icons button sit on the right of the dock. Click to open a panel with Wi-Fi/Bluetooth toggles, brightness and volume.
- **Clock and date in the dock:** click to open a calendar.
- **Status panel:** Wi-Fi networks (connect with a password), Bluetooth devices, audio output and per-app volume.
- **Notification history:** the last 10 notifications in the status panel. Mute any app's notifications in the notch with one click. Consecutive messages from the same sender stack into one card as "+n".
- **Right-click the Start button:** the Win+X menu items (Settings, Task Manager, Terminal, Shut down, etc.) in the Cyexs style.
- **Updates come from this repository:** the app downloads new versions from [CyexsDock releases](https://github.com/Cyexs/CyexsDock/releases), signed with the CyexsDock key.
- **Name and icon:** the app is called Cyexs and uses the cat logo.
- **Fixes:** Wi-Fi/Bluetooth toggles, clicking long right-click menus, and the onboarding tour showing on every launch.

## Install

Download the installer from the [releases page](https://github.com/Cyexs/CyexsDock/releases/latest).

### Build from source

Requirements:

- [Rust](https://rustup.rs) (stable, MSVC)
- Visual Studio Build Tools with the "Desktop development with C++" workload
- [Bun](https://bun.sh)
- WebView2 (already on Windows 11)

```bash
bun install --frozen-lockfile
bun run tauri build --no-bundle
```

Output: `src-tauri/target/release/cyexs.exe`. If the folder path is too long the build can fail with `LNK1104`; set `CARGO_TARGET_DIR` to a short folder (e.g. `C:\cyexs-build`).

## Good to know

- **Antivirus warnings:** the app is unsigned and uses Windows features such as a keyboard hook and window management to replace the taskbar. Some antivirus products (e.g. Kaspersky) may flag it.
- **Start menu:** the Windows taskbar is hidden, so the Start menu opens over the dock. This is Windows behavior.
- **All settings:** see [SETTINGS.md](SETTINGS.md) for every Nectar setting.

## Thanks

To [kua8](https://github.com/kua8) for building Nectar, and to the Bloom project Nectar is based on.
