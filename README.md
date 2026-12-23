<div align="center">

<img src="assets/simge/cyexs-1024.png" width="128" alt="CyexsDock logo" />

# CyexsDock

**A notch and a dock for Windows 11. Light, native, free.**

[Download](https://github.com/Cyexs/CyexsDock/releases/latest) · [Türkçe](README.tr.md)

<img src="docs/pictures/panels.png" alt="Prayer times, quick controls, calendar and prices in the open notch, in the light of the afternoon" />

</div>

A small notch at the top of the screen opens into music, search, a calendar, notes, clipboard history and more. A dock takes the place of the Windows taskbar.

## What is in it

- **Daylight:** the glass and its colour follow the time of day, from dawn over noon and dusk into the night. There are eleven other themes.
- **Prayer times:** the sun's way across the day, the time left and a word when a time comes. Diyanet's method, from [Aladhan](https://aladhan.com). A month is kept, so it works offline.
- **Currency and gold:** eight prices in Turkish lira and one box that converts all of them.
- **Calendar and to-do:** type "dentist friday at 10" or "cuma saat 10'da dişçi". Türkiye's public holidays, and calendars you follow by link.
- **AI chat:** ask Gemini, Claude or ChatGPT with your own key, or Claude Code if it is installed, with pictures, PDFs and text files. The other AI sites are one click away.
- **Focus mode:** a timer that holds the notch's notifications back and names them when it ends. Windows' own banners are not held back.
- **Clipboard history:** text, links, pictures and files, to search, pin and drag out. Copies from password managers are left out unless you say otherwise.
- **And:** music with lyrics, app and file search, weather, a timer, wallpapers, screenshots, file conversion, a file shelf, a task manager, screen time, Windows notifications and quick controls.
- **The dock:** pinned and running apps with previews, tray icons, battery and sound. The clock opens a month and year calendar where you can write reminders. If CyexsDock ever stops, the Windows taskbar comes back by itself.

Version 2 is a native Rust program of about 3 MB. On one PC it used 88 MB of memory after half an hour of use.

## Install

Download `CyexsDock-Setup` from the [releases page](https://github.com/Cyexs/CyexsDock/releases/latest). It installs for you alone and needs no administrator. Updates are signed and are installed only when you say so.

The program has no paid code signing certificate, so Windows may say "Windows protected your PC". Some antivirus products may warn too, because a dock has to hide the taskbar and listen for keys.

### Not in version 2 yet

The cat, CalDAV accounts and folder stacks of version 1. Stay on [1.11.1](https://github.com/Cyexs/CyexsDock/releases/tag/v1.11.1) if you need them.

## What goes online

There is no account and no tracking. Requests go out only for what you use: GitHub (updates), Open-Meteo (weather and finding your town), Aladhan (prayer times), finans.truncgil.com (prices), LRCLIB (lyrics, off at first), Wallhaven, Picsum and Bing (wallpapers), the calendars you add, and the AI service you chat with (your message, its files and that chat so far). AI keys stay in Windows' Credential Manager.

## Build it

You need Rust (stable, MSVC) and the Visual Studio C++ build tools.

```powershell
cd native
cargo test
cargo build --release
```

How it is put together is in [native/docs/ARCHITECTURE.md](native/docs/ARCHITECTURE.md). The code of version 1 is at the tag [v1.11.1](https://github.com/Cyexs/CyexsDock/tree/v1.11.1).

## Licence and thanks

CyexsDock is [GPL-3.0](LICENSE). Version 2 is built on [PixelPerch](https://github.com/Rover1218/PixelPerch) by Rover1218, whose code is under the MIT licence ([notice](native/LICENSE-PixelPerch)). Version 1 was built on [Nectar](https://github.com/kua8/Nectar) by kua8.
